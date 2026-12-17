//! The client of the miner HTTP service (Dokumentasi.md section 6.6).
//!
//! The endpoint comes from the metagraph and the miner controls it, so the client
//! refuses the addresses that may point back into the validator's own network, it
//! follows no redirect, it reads at most 256 KiB, and it signs a fresh nonce for
//! every attempt through the sidecar.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use tera_core::error::RejectReason;
use tera_core::types::MinerFailure;
use tera_core::wire::{OptimizeRequest, OptimizeResponse};
use tera_sidecar_client::{Sidecar, SidecarError};

/// The target of the signed request; the miner signs the same string.
pub const OPTIMIZE_TARGET: &str = "/v1/optimize";

/// The most bytes the answer of a miner may have.
pub const MAX_RESPONSE_BYTES: usize = 256 * 1024;

/// A miner the validator can talk to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinerEndpoint {
    /// The hotkey of the miner; the request is signed for it.
    pub hotkey: String,
    /// The address the miner serves on.
    pub address: SocketAddr,
}

/// The client of the miner HTTP service.
pub struct MinerClient {
    http: reqwest::Client,
    sidecar: Arc<dyn Sidecar>,
    allow_private: bool,
    timeout: Duration,
}

impl MinerClient {
    /// Build the client.
    ///
    /// # Panics
    ///
    /// Panics when the HTTP client cannot be built, which happens only when the TLS
    /// backend is missing; the client of the skeleton speaks plain HTTP.
    #[must_use]
    pub fn new(sidecar: Arc<dyn Sidecar>, allow_private: bool, timeout: Duration) -> Self {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            // The proxy of the environment is not followed: the address of the miner is
            // the one the metagraph names, and a proxy would put a third party on the
            // path of a signed request.
            .no_proxy()
            .timeout(timeout)
            .build()
            .expect("the HTTP client of the miner builds");
        Self {
            http,
            sidecar,
            allow_private,
            timeout,
        }
    }

    /// The time budget of one request.
    #[must_use]
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Send the request to the miner and read the answer.
    ///
    /// # Errors
    ///
    /// Returns [`MinerFailure`] when the miner cannot be reached, does not answer in
    /// time, answers with an HTTP failure, or answers with something that is not a
    /// valid response of the round.
    pub async fn optimize(
        &self,
        endpoint: &MinerEndpoint,
        request: &OptimizeRequest,
    ) -> Result<OptimizeResponse, MinerFailure> {
        if !self.allow_private && !is_public(endpoint.address.ip()) {
            return Err(MinerFailure {
                reason: RejectReason::MinerUnreachable,
                detail: format!(
                    "the address {} is not public; set PGFIN_ALLOW_PRIVATE_MINERS=1 for local development",
                    endpoint.address.ip()
                ),
            });
        }

        let body = serde_json::to_vec(request).map_err(|error| MinerFailure {
            reason: RejectReason::ResponseInvalid,
            detail: format!("the request cannot be serialized: {error}"),
        })?;

        let headers = self
            .sidecar
            .sign_request("POST", OPTIMIZE_TARGET, &body, &endpoint.hotkey)
            .await
            .map_err(|error| match error {
                SidecarError::Timeout(_) => MinerFailure {
                    reason: RejectReason::MinerTimeout,
                    detail: format!("the sidecar did not sign the request in time: {error}"),
                },
                other => MinerFailure {
                    reason: RejectReason::MinerUnreachable,
                    detail: format!("the sidecar did not sign the request: {other}"),
                },
            })?;

        let mut builder = self
            .http
            .post(format!("http://{}{OPTIMIZE_TARGET}", endpoint.address))
            .header(reqwest::header::CONTENT_TYPE, "application/json");
        for (name, value) in &headers {
            builder = builder.header(name, value);
        }

        let response = builder.body(body).send().await.map_err(|error| {
            if error.is_timeout() {
                MinerFailure {
                    reason: RejectReason::MinerTimeout,
                    detail: format!("the miner did not answer in time: {error}"),
                }
            } else {
                MinerFailure {
                    reason: RejectReason::MinerUnreachable,
                    detail: format!("the miner is not reachable: {error}"),
                }
            }
        })?;

        let buffer = read_answer(response).await?;

        let response: OptimizeResponse =
            serde_json::from_slice(&buffer).map_err(|error| MinerFailure {
                reason: RejectReason::ResponseInvalid,
                detail: format!("the answer of the miner is not a valid response: {error}"),
            })?;

        if let Some(failure) = answer_of_another_request(request, &response) {
            return Err(failure);
        }

        response.validate().map_err(|error| MinerFailure {
            reason: RejectReason::ResponseInvalid,
            detail: format!("the answer of the miner is not valid: {error}"),
        })?;

        Ok(response)
    }
}

/// Read the answer of the miner, refusing one that may be larger than the limit.
///
/// The announced length is refused before a byte of the body is read, so an oversized
/// answer is never materialised; the check of the accumulated size is the guard of a
/// chunk that lies about its length.
async fn read_answer(response: reqwest::Response) -> Result<Vec<u8>, MinerFailure> {
    let status = response.status();
    if !status.is_success() {
        return Err(MinerFailure {
            reason: RejectReason::MinerHttpError,
            detail: format!("the miner answered with {status}"),
        });
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
    {
        return Err(MinerFailure {
            reason: RejectReason::ResponseInvalid,
            detail: format!("the answer of the miner is larger than {MAX_RESPONSE_BYTES} bytes"),
        });
    }

    let mut buffer = Vec::new();
    let mut stream = response;
    while let Some(chunk) = stream.chunk().await.map_err(|error| {
        if error.is_timeout() {
            MinerFailure {
                reason: RejectReason::MinerTimeout,
                detail: format!("the answer of the miner did not come in time: {error}"),
            }
        } else {
            MinerFailure {
                reason: RejectReason::MinerHttpError,
                detail: format!("the answer of the miner broke: {error}"),
            }
        }
    })? {
        if buffer.len() + chunk.len() > MAX_RESPONSE_BYTES {
            return Err(MinerFailure {
                reason: RejectReason::ResponseInvalid,
                detail: format!(
                    "the answer of the miner is larger than {MAX_RESPONSE_BYTES} bytes"
                ),
            });
        }
        buffer.extend_from_slice(&chunk);
    }
    Ok(buffer)
}

/// The failure of an answer that answers another request.
///
/// The answer repeats the identifier of the request it answers, and it names the task and
/// the round of that request. An answer of another request of the same round is not the
/// answer of this one, and the wire of the section 5.3 binds it to the request.
fn answer_of_another_request(
    request: &OptimizeRequest,
    response: &OptimizeResponse,
) -> Option<MinerFailure> {
    if response.request_id == request.request_id
        && response.task_id == request.task_id
        && response.round_id == request.round_id
    {
        return None;
    }
    Some(MinerFailure {
        reason: RejectReason::ResponseInvalid,
        detail: format!(
            "the answer belongs to the request {} of the task {} of the round {}, not to the request {} of the task {} of the round {}",
            response.request_id,
            response.task_id,
            response.round_id,
            request.request_id,
            request.task_id,
            request.round_id
        ),
    })
}

/// Whether the address may be reached from outside, as section 6.6 asks.
///
/// An address that carries an IPv4 address inside an IPv6 one is judged by that address, so
/// `::ffff:127.0.0.1`, the older `::127.0.0.1`, and the translatable `::ffff:0:127.0.0.1`
/// are the loopback they hide. The documentation and the benchmark blocks are never routed
/// on a public network, so they are refused like a private address.
#[must_use]
pub fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => match v6.to_ipv4().or_else(|| translatable_v4(v6)) {
            Some(v4) => is_public_v4(v4),
            None => is_public_v6(v6),
        },
    }
}

/// The IPv4 address that an IPv6 address hides in the translatable form of RFC 6052.
///
/// The prefix `::ffff:0:0:0/96` carries an IPv4 address inside an IPv6 one, and a gateway
/// that translates it reaches that address. Rust knows the mapped form and the older
/// compatible form, but not this one.
fn translatable_v4(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    let segments = v6.segments();
    if segments[0] == 0
        && segments[1] == 0
        && segments[2] == 0
        && segments[3] == 0
        && segments[4] == 0xffff
        && segments[5] == 0
    {
        let [high, low] = [segments[6], segments[7]];
        Some(Ipv4Addr::new(
            (high >> 8) as u8,
            (high & 0xff) as u8,
            (low >> 8) as u8,
            (low & 0xff) as u8,
        ))
    } else {
        None
    }
}

/// Whether the IPv4 address may be reached from outside.
fn is_public_v4(v4: Ipv4Addr) -> bool {
    !v4.is_loopback()
        && !v4.is_private()
        && !v4.is_link_local()
        && !v4.is_multicast()
        && !v4.is_unspecified()
        && !v4.is_broadcast()
        && !is_cgnat(v4)
        && !is_reserved_v4(v4)
}

/// Whether the IPv6 address may be reached from outside.
fn is_public_v6(v6: Ipv6Addr) -> bool {
    !v6.is_loopback()
        && !v6.is_unique_local()
        && !v6.is_unicast_link_local()
        && !v6.is_multicast()
        && !v6.is_unspecified()
        && !is_reserved_v6(v6)
}

/// Whether the address is in the range 100.64.0.0/10, the carrier grade NAT.
fn is_cgnat(address: Ipv4Addr) -> bool {
    let octets = address.octets();
    octets[0] == 100 && (octets[1] & 0b1100_0000) == 0b0100_0000
}

/// Whether the IPv4 address is in a block that no public network routes.
///
/// The block holds the addresses of the documentation of RFC 5737, the benchmark block of
/// RFC 2544, the assignments of RFC 6890, and the reserved block of RFC 1112.
fn is_reserved_v4(address: Ipv4Addr) -> bool {
    let octets = address.octets();
    let first = octets[0];
    let second = octets[1];
    let third = octets[2];
    // 0.0.0.0/8, "this network".
    first == 0
        // 192.0.0.0/24, the assignments of the IETF.
        || (first == 192 && second == 0 && third == 0)
        // 192.0.2.0/24, the documentation of RFC 5737.
        || (first == 192 && second == 0 && third == 2)
        // 192.88.99.0/24, the anycast of the 6to4 relays of RFC 3056.
        || (first == 192 && second == 88 && third == 99)
        // 198.18.0.0/15, the benchmark of RFC 2544.
        || (first == 198 && (second == 18 || second == 19))
        // 198.51.100.0/24, the documentation of RFC 5737.
        || (first == 198 && second == 51 && third == 100)
        // 203.0.113.0/24, the documentation of RFC 5737.
        || (first == 203 && second == 0 && third == 113)
        // 240.0.0.0/4, the reserved block of RFC 1112.
        || (240..=255).contains(&first)
}

/// Whether the IPv6 address is in a block that no public network routes.
///
/// The block holds the documentation of RFC 3849, the benchmark of RFC 5180, the
/// discard-only block of RFC 6666, and the special-purpose blocks of RFC 6890. The blocks
/// that carry an IPv4 address inside an IPv6 one are refused as well, because a gateway
/// that translates them reaches the IPv4 address they hide.
fn is_reserved_v6(address: Ipv6Addr) -> bool {
    let segments = address.segments();
    // 100::/64, the discard-only block.
    if segments[0] == 0x0100 && segments[1..4].iter().all(|part| *part == 0) {
        return true;
    }
    // 2001::/23, the assignments of the IETF: the Teredo of RFC 4380, the benchmark of
    // RFC 5180, the ORCHID of RFC 4843, the ORCHIDv2 of RFC 7343, and the anycast of the
    // protocols. None of them is routed on a public network.
    if segments[0] == 0x2001 && segments[1] <= 0x01ff {
        return true;
    }
    // 2001:db8::/32, the documentation of RFC 3849.
    if segments[0] == 0x2001 && segments[1] == 0x0db8 {
        return true;
    }
    // 64:ff9b::/32, the NAT64 of RFC 6052, which carries an IPv4 address inside.
    if segments[0] == 0x0064 && segments[1] == 0xff9b {
        return true;
    }
    // 2002::/16, the 6to4 of RFC 3056, which carries an IPv4 address inside.
    if segments[0] == 0x2002 {
        return true;
    }
    // 3ffe::/16, the 6bone of RFC 3701, which went back to the unallocated pool.
    if segments[0] == 0x3ffe {
        return true;
    }
    // 5f00::/16, the segment routing of RFC 9602.
    if segments[0] == 0x5f00 {
        return true;
    }
    // fec0::/10, the site-local block of RFC 3879, which is never routed.
    if segments[0] & 0xffc0 == 0xfec0 {
        return true;
    }
    // 3fff::/20, the documentation of RFC 9637.
    if segments[0] == 0x3fff && segments[1] & 0xf000 == 0 {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use super::{MAX_RESPONSE_BYTES, is_public};

    /// Whether the address is refused as a private one.
    fn refused(address: &str) -> bool {
        !is_public(address.parse::<IpAddr>().expect("the address parses"))
    }

    #[test]
    fn the_private_addresses_are_refused() {
        for address in [
            "127.0.0.1",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "fc00::1",
            "fe80::1",
            "ff02::1",
        ] {
            assert!(refused(address), "the address {address} is refused");
        }
    }

    #[test]
    fn an_ipv4_mapped_address_is_judged_by_the_address_it_hides() {
        assert!(refused("::ffff:127.0.0.1"), "the loopback is refused");
        assert!(refused("::ffff:10.0.0.1"), "the private address is refused");
        assert!(
            refused("::ffff:192.168.1.1"),
            "the private address is refused"
        );
        assert!(
            !refused("::ffff:93.184.216.34"),
            "a public address stays public"
        );
    }

    #[test]
    fn an_ipv4_compatible_address_is_judged_by_the_address_it_hides() {
        // The older form of the same thing, `::a.b.c.d`, hides the address as well.
        assert!(refused("::127.0.0.1"), "the loopback is refused");
        assert!(refused("::10.0.0.1"), "the private address is refused");
        assert!(refused("::169.254.1.1"), "the link-local is refused");
        assert!(!refused("::93.184.216.34"), "a public address stays public");
    }

    #[test]
    fn an_ipv4_translatable_address_is_judged_by_the_address_it_hides() {
        // The prefix `::ffff:0:0:0/96` of RFC 6052 carries an IPv4 address inside an IPv6
        // one, and a gateway that translates it reaches that address.
        assert!(refused("::ffff:0:127.0.0.1"), "the loopback is refused");
        assert!(
            refused("::ffff:0:10.0.0.1"),
            "the private address is refused"
        );
        assert!(refused("::ffff:0:169.254.1.1"), "the link-local is refused");
        assert!(
            !refused("::ffff:0:93.184.216.34"),
            "a public address stays public"
        );
    }

    #[test]
    fn the_blocks_that_carry_an_ipv4_address_inside_are_refused() {
        // A gateway that translates one of these addresses reaches the IPv4 address it
        // hides, so an allowlist of IPv4 addresses does not hold them out.
        for address in [
            "64:ff9b::7f00:1", // the NAT64 of RFC 6052
            "64:ff9b::a00:1",  // the NAT64 of RFC 6052
            "2002:7f00:1::",   // the 6to4 of RFC 3056
            "2002:a00:1::",    // the 6to4 of RFC 3056
            "2001::1",         // the Teredo of RFC 4380
            "2001:1::1",       // the Teredo of RFC 4380
        ] {
            assert!(refused(address), "the address {address} is refused");
        }
    }

    #[test]
    fn the_special_purpose_blocks_are_refused() {
        for address in [
            "192.88.99.1", // the anycast of the 6to4 relays
            "2001:10::1",  // the ORCHID of RFC 4843
            "2001:20::1",  // the ORCHIDv2 of RFC 7343
            "3ffe::1",     // the 6bone of RFC 3701
            "5f00::1",     // the segment routing of RFC 9602
            "fec0::1",     // the site-local block of RFC 3879
            "3fff::1",     // the documentation of RFC 9637
        ] {
            assert!(refused(address), "the address {address} is refused");
        }
    }

    #[test]
    fn the_documentation_and_the_benchmark_blocks_are_refused() {
        for address in [
            "192.0.2.1",
            "198.51.100.1",
            "203.0.113.1",
            "198.18.0.1",
            "198.19.255.255",
            "240.0.0.1",
            "2001:db8::1",
            "2001:2::1",
            "100::1",
        ] {
            assert!(refused(address), "the address {address} is refused");
        }
    }

    #[test]
    fn the_public_addresses_stay_public() {
        for address in ["93.184.216.34", "8.8.8.8", "2606:2800:220:1::1"] {
            assert!(!refused(address), "the address {address} stays public");
        }
    }

    #[test]
    fn the_mapped_address_is_the_address_it_hides() {
        let v4 = Ipv4Addr::LOCALHOST;
        let v6 = Ipv6Addr::new(0, 0, 0, 0, 0, 0xffff, 0x7f00, 0x0001);
        assert_eq!(v6.to_ipv4_mapped(), Some(v4));
        assert!(!is_public(IpAddr::V6(v6)));
    }

    #[test]
    fn the_answer_of_a_miner_holds_at_most_256_kib() {
        assert_eq!(MAX_RESPONSE_BYTES, 256 * 1024);
    }
}

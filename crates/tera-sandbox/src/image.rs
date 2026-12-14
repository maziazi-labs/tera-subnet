//! The image of a dataset family (Dokumentasi.md sections 8.1 and 8.8).
//!
//! One image per dataset family, pinned by digest. The validator pulls the published image
//! and refuses to start when the digest or the architecture differs from the lock of the
//! task, so the name of the image is never built from the answer of a miner.

/// The registry that holds the published images.
pub const IMAGE_REGISTRY: &str = "ghcr.io/maziazi-labs";

/// The families of the images, one per dataset family (section 8.8).
pub const IMAGE_FAMILIES: [&str; 4] = ["tpch", "job", "audit", "django"];

/// The tasks of every family (section 8.8).
const TASKS_OF_FAMILY: [(&str, &str); 5] = [
    ("tpch_q09_profit_measure", "tpch"),
    ("tpch_q18_large_volume", "tpch"),
    ("job_17a_multi_join", "job"),
    ("oss_supabase_audit_filter", "audit"),
    ("oss_django_orm_pagination", "django"),
];

/// The error of an image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImageError {
    /// The family of the image is not one of the families of the specification.
    UnknownFamily(String),
    /// The digest of the image is not a digest.
    BadDigest(String),
    /// The PostgreSQL version of the image is not the version of the specification.
    BadVersion(u16),
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownFamily(family) => {
                write!(
                    formatter,
                    "the family {family} is not a family of the images"
                )
            }
            Self::BadDigest(digest) => write!(formatter, "the digest {digest} is not a digest"),
            Self::BadVersion(version) => write!(
                formatter,
                "the image holds PostgreSQL {version}, the version of the specification is 16"
            ),
        }
    }
}

impl std::error::Error for ImageError {}

/// The image of a dataset family, as the lock of a task records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxImage {
    /// The family of the dataset.
    pub family: String,
    /// The digest of the image.
    pub digest: String,
    /// The version of PostgreSQL of the image.
    pub postgres_version: u16,
    /// The architecture the image was measured on.
    pub arch: String,
}

impl SandboxImage {
    /// The name of the image, with the digest that pins it.
    #[must_use]
    pub fn image_ref(&self) -> String {
        format!(
            "{IMAGE_REGISTRY}/tera-subnet-sandbox-{}@{}",
            self.family, self.digest
        )
    }

    /// Check the image against the specification.
    ///
    /// # Errors
    ///
    /// Returns [`ImageError`] when the family is not a family of the specification, when the
    /// digest is not a digest, or when the version of PostgreSQL is not the version of the
    /// specification.
    pub fn validate(&self) -> Result<(), ImageError> {
        if !IMAGE_FAMILIES.contains(&self.family.as_str()) {
            return Err(ImageError::UnknownFamily(self.family.clone()));
        }
        if !is_digest(&self.digest) {
            return Err(ImageError::BadDigest(self.digest.clone()));
        }
        if self.postgres_version != crate::settings::POSTGRES_VERSION {
            return Err(ImageError::BadVersion(self.postgres_version));
        }
        Ok(())
    }
}

/// The family of the image of a task (section 8.8).
#[must_use]
pub fn family_of_task(task_id: &str) -> Option<&'static str> {
    TASKS_OF_FAMILY
        .iter()
        .find(|(task, _)| *task == task_id)
        .map(|(_, family)| *family)
}

/// The name of the image of a family, as the local build writes it.
#[must_use]
pub fn local_image_ref(family: &str) -> String {
    format!("tera-sandbox-{family}:local")
}

/// Whether a digest is a digest of an image: `sha256:` and 64 hexadecimal characters.
#[must_use]
pub fn is_digest(digest: &str) -> bool {
    let Some(rest) = digest.strip_prefix("sha256:") else {
        return false;
    };
    rest.len() == 64 && rest.chars().all(|c| c.is_ascii_hexdigit())
}

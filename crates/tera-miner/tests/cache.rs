//! The tests of the answer cache (Dokumentasi.md sections 3.3 and 6.8).
//!
//! The cache is keyed by the task and the round: every validator of the round gets the
//! same answer, and the answer that is in flight is computed once.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tera_core::wire::Solution;
use tera_miner::cache::{Answer, AnswerCache, CacheKey};
use tera_miner::strategy::StrategyError;

/// A solution that says which answer it is.
fn solution(marker: &str) -> Solution {
    Solution {
        rewritten_sql: format!("SELECT '{marker}'"),
        new_indexes: Vec::new(),
    }
}

/// The key of one round.
fn key(task: &str, round: u64) -> CacheKey {
    CacheKey {
        task_id: task.to_string(),
        round_id: round,
    }
}

#[tokio::test]
async fn the_same_round_gets_the_same_answer() {
    let cache = AnswerCache::new();
    let calls = Arc::new(AtomicUsize::new(0));

    let first = cache
        .get_or_compute(key("task", 7), {
            let calls = Arc::clone(&calls);
            move || {
                Box::pin(async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(Answer {
                        solution: solution("first"),
                        note: Some("the first answer".to_string()),
                    })
                })
            }
        })
        .await
        .expect("the answer is computed");

    let second = cache
        .get_or_compute(key("task", 7), {
            let calls = Arc::clone(&calls);
            move || {
                Box::pin(async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(Answer {
                        solution: solution("second"),
                        note: None,
                    })
                })
            }
        })
        .await
        .expect("the answer is computed");

    assert_eq!(first.solution, solution("first"));
    assert_eq!(second, first);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn another_round_gets_another_answer() {
    let cache = AnswerCache::new();
    let calls = Arc::new(AtomicUsize::new(0));

    for round in 1..=2 {
        let _ = cache
            .get_or_compute(key("task", round), {
                let calls = Arc::clone(&calls);
                move || {
                    Box::pin(async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        Ok(Answer {
                            solution: solution(&format!("round {round}")),
                            note: None,
                        })
                    })
                }
            })
            .await
            .expect("the answer is computed");
    }

    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(cache.len(), 2);
}

#[tokio::test]
async fn an_answer_in_flight_is_computed_once() {
    let cache = Arc::new(AnswerCache::new());
    let calls = Arc::new(AtomicUsize::new(0));

    let mut handles = Vec::new();
    for _ in 0..4 {
        let cache = Arc::clone(&cache);
        let calls = Arc::clone(&calls);
        handles.push(tokio::spawn(async move {
            cache
                .get_or_compute(key("task", 9), move || {
                    let calls = Arc::clone(&calls);
                    Box::pin(async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                        Ok(Answer {
                            solution: solution("shared"),
                            note: None,
                        })
                    })
                })
                .await
                .expect("the answer is computed")
        }));
    }

    let mut answers = Vec::new();
    for handle in handles {
        answers.push(handle.await.expect("the task finishes"));
    }

    for answer in &answers {
        assert_eq!(answer.solution, solution("shared"));
    }
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_failure_is_not_kept() {
    let cache = AnswerCache::new();
    let calls = Arc::new(AtomicUsize::new(0));

    let failed = cache
        .get_or_compute(key("task", 3), {
            let calls = Arc::clone(&calls);
            move || {
                Box::pin(async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Err(StrategyError::Failed(
                        "the model is not reachable".to_string(),
                    ))
                })
            }
        })
        .await;

    assert!(failed.is_err());
    assert!(cache.is_empty());

    let answered = cache
        .get_or_compute(key("task", 3), {
            let calls = Arc::clone(&calls);
            move || {
                Box::pin(async move {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(Answer {
                        solution: solution("after the failure"),
                        note: None,
                    })
                })
            }
        })
        .await
        .expect("the answer is computed");

    assert_eq!(answered.solution, solution("after the failure"));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

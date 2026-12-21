use super::*;

const A_MOMENT: Duration = Duration::from_millis(1);
const JUST_UNDER_THE_REQUEST_INTERVAL: Duration = Duration::from_millis(1_999);
const JUST_UNDER_THE_BACKOFF: Duration = Duration::from_millis(59_999);

fn pace() -> Pace {
    Pace::new(&Config {
        interval: Duration::from_mins(15),
        request_interval: Duration::from_secs(2),
        rate_limit_backoff: Duration::from_mins(1),
    })
}

#[tokio::test(start_paused = true)]
async fn the_first_request_may_go_at_once() {
    assert!(pace().allows_a_request());
}

#[tokio::test(start_paused = true)]
async fn an_answer_holds_the_next_request_back_for_the_request_interval() {
    let mut pace = pace();

    pace.space_out();

    tokio::time::advance(JUST_UNDER_THE_REQUEST_INTERVAL).await;
    assert!(!pace.allows_a_request());
    tokio::time::advance(A_MOMENT).await;
    assert!(pace.allows_a_request());
}

#[tokio::test(start_paused = true)]
async fn a_429_holds_the_next_request_back_for_the_backoff() {
    let mut pace = pace();

    pace.back_off();

    tokio::time::advance(JUST_UNDER_THE_BACKOFF).await;
    assert!(!pace.allows_a_request());
    tokio::time::advance(A_MOMENT).await;
    assert!(pace.allows_a_request());
}

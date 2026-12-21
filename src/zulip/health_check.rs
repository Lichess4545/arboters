use crate::health::{Check, Failure};

use super::{Api, ApiError};

impl Check for Api {
    async fn check(&self) -> Result<(), Failure> {
        self.own_user().await.map(drop).map_err(failure_of)
    }
}

fn failure_of(error: ApiError) -> Failure {
    match &error {
        ApiError::Rejected { status, .. } | ApiError::Unreadable { status, .. } => {
            Failure::refused(*status, error)
        }
        ApiError::Request(_) | ApiError::BadEventQueue => Failure::recoverable(error),
    }
}

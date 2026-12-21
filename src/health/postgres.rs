use sqlx::PgPool;
use sqlx::postgres::{PgDatabaseError, PgSeverity};

use super::{Check, Failure};

impl Check for PgPool {
    async fn check(&self) -> Result<(), Failure> {
        sqlx::query!("SELECT FROM subscriptions, responses LIMIT 0")
            .execute(self)
            .await
            .map(drop)
            .map_err(failure_of)
    }
}

fn failure_of(error: sqlx::Error) -> Failure {
    if may_pass_on_its_own(&error) {
        Failure::recoverable(error)
    } else {
        Failure::fatal(error)
    }
}

// https://www.postgresql.org/docs/current/errcodes-appendix.html#ERRCODES-TABLE
const SQLSTATE_CLASS_LENGTH: usize = 2;
const CONNECTION_EXCEPTION: &str = "08";
const TRANSACTION_ROLLBACK: &str = "40";
const INSUFFICIENT_RESOURCES: &str = "53";
const OPERATOR_INTERVENTION: &str = "57";
const SYSTEM_ERROR: &str = "58";
const INVALID_AUTHORIZATION_SPECIFICATION: &str = "28";
const INVALID_CATALOG_NAME: &str = "3D";
const SYNTAX_ERROR_OR_ACCESS_RULE_VIOLATION: &str = "42";
const INTERNAL_ERROR: &str = "XX";

fn may_pass_on_its_own(error: &sqlx::Error) -> bool {
    let sqlx::Error::Database(refusal) = error else {
        return matches!(
            error,
            sqlx::Error::Io(_) | sqlx::Error::PoolTimedOut | sqlx::Error::Protocol(_)
        );
    };
    let class = refusal
        .code()
        .and_then(|code| code.get(..SQLSTATE_CLASS_LENGTH).map(str::to_owned));
    match class.as_deref() {
        Some(
            CONNECTION_EXCEPTION
            | TRANSACTION_ROLLBACK
            | INSUFFICIENT_RESOURCES
            | OPERATOR_INTERVENTION
            | SYSTEM_ERROR,
        ) => true,
        Some(
            INVALID_AUTHORIZATION_SPECIFICATION
            | INVALID_CATALOG_NAME
            | SYNTAX_ERROR_OR_ACCESS_RULE_VIOLATION
            | INTERNAL_ERROR,
        ) => false,
        _ => matches!(
            refusal
                .try_downcast_ref::<PgDatabaseError>()
                .map(PgDatabaseError::severity),
            Some(PgSeverity::Fatal | PgSeverity::Panic)
        ),
    }
}

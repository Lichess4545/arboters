use sqlx::PgPool;
use time::OffsetDateTime;

use crate::game_monitor::{Fixture, League};

use super::StoreError;

pub trait RecheckStore: Clone + Send + Sync + 'static {
    fn resume_point(
        &self,
        league: &League,
        fixture: &Fixture,
    ) -> impl Future<Output = Result<Option<OffsetDateTime>, StoreError>> + Send;

    fn set_resume_point(
        &self,
        league: &League,
        fixture: &Fixture,
        resume_from: OffsetDateTime,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
}

#[derive(Clone, Debug)]
pub struct PostgresRecheckStore {
    pool: PgPool,
}

impl PostgresRecheckStore {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl RecheckStore for PostgresRecheckStore {
    async fn resume_point(
        &self,
        league: &League,
        fixture: &Fixture,
    ) -> Result<Option<OffsetDateTime>, StoreError> {
        let resume_from = sqlx::query_scalar!(
            r#"
            SELECT resume_from
            FROM rechecks
            JOIN leagues ON leagues.id = rechecks.league_id
            WHERE source = $1 AND key = $2 AND white = $3 AND black = $4
            "#,
            league.source.as_str(),
            league.key.as_str(),
            fixture.white.as_str(),
            fixture.black.as_str(),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(resume_from)
    }

    async fn set_resume_point(
        &self,
        league: &League,
        fixture: &Fixture,
        resume_from: OffsetDateTime,
    ) -> Result<(), StoreError> {
        sqlx::query!(
            r#"
            INSERT INTO rechecks (league_id, white, black, resume_from)
            SELECT id, $3, $4, $5 FROM leagues WHERE source = $1 AND key = $2
            ON CONFLICT (league_id, white, black) DO UPDATE SET resume_from = EXCLUDED.resume_from
            "#,
            league.source.as_str(),
            league.key.as_str(),
            fixture.white.as_str(),
            fixture.black.as_str(),
            resume_from,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;

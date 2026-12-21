use metrics::{describe_gauge, gauge};
use sqlx::PgPool;

const CONNECTIONS: &str = "arboters_postgres_connections";
const MAX_CONNECTIONS: &str = "arboters_postgres_max_connections";

pub fn describe() {
    describe_gauge!(
        CONNECTIONS,
        "Connections the Postgres pool holds, by whether they are idle or in use"
    );
    describe_gauge!(
        MAX_CONNECTIONS,
        "The most connections the Postgres pool opens"
    );
}

pub fn sample(pool: &PgPool) {
    let idle = u32::try_from(pool.num_idle()).unwrap_or(u32::MAX);
    gauge!(CONNECTIONS, "state" => "idle").set(idle);
    gauge!(CONNECTIONS, "state" => "in_use").set(pool.size().saturating_sub(idle));
    gauge!(MAX_CONNECTIONS).set(pool.options().get_max_connections());
}

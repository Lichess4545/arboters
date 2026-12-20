CREATE TABLE rechecks (
    league_id BIGINT NOT NULL REFERENCES leagues (id),
    white TEXT NOT NULL CHECK (white <> '' AND white = lower(white)),
    black TEXT NOT NULL CHECK (black <> '' AND black = lower(black)),
    resume_from TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (league_id, white, black)
);

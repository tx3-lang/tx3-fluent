-- Selections name deployments: a registration on one TII profile. The old
-- rows named registrations bound to one profile and cannot be mapped, so they
-- are discarded and users select again; users and quota rows are kept.
DROP TABLE selections;

CREATE TABLE selections (
    sub TEXT NOT NULL REFERENCES users (sub) ON DELETE CASCADE,
    slug TEXT NOT NULL,
    profile TEXT NOT NULL,
    -- The deployment's revision when it was selected.
    revision TEXT NOT NULL,
    selected_at INTEGER NOT NULL,
    PRIMARY KEY (sub, slug, profile)
);

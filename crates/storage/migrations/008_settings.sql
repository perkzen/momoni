-- Local switches. A missing row means off.
CREATE TABLE settings (
    name TEXT PRIMARY KEY,
    enabled INTEGER NOT NULL CHECK(enabled IN (0, 1))
) STRICT;

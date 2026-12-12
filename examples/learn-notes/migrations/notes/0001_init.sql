-- Migration 0001_init of the schema "notes" (SQLite), written by `hex db generate`.
-- It may be edited, for instance to fill a table.

create table "notes" (
  "id" integer not null primary key,
  "title" text not null check (length("title") <= 80),
  "body" text not null,
  "added" text not null default (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

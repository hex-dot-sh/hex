-- Migration 0001_init of the schema "notes" (SQLite), written by `hex db generate`.
-- It may be edited, for instance to fill a table.

create table "users" (
  "id" integer not null primary key,
  "name" text not null unique check (length("name") <= 20),
  "joined" text not null default (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
create table "notes" (
  "id" integer not null primary key,
  "author_id" integer not null references "users" ("id"),
  "title" text not null check (length("title") <= 80),
  "body" text not null,
  "added" text not null default (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);
create index "notes_author_id_idx" on "notes" ("author_id");

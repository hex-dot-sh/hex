-- Migration 0001_init of the schema "notes-pg" (Postgres), written by `hex db generate`.
-- It may be edited, for instance to fill a table.

create table "users" (
  "id" bigint not null primary key generated always as identity,
  "name" varchar(20) collate "C" not null unique,
  "joined" timestamptz(3) not null default now()
);
create table "notes" (
  "id" bigint not null primary key generated always as identity,
  "author_id" bigint not null references "users" ("id"),
  "title" varchar(80) collate "C" not null,
  "body" text collate "C" not null,
  "added" timestamptz(3) not null default now()
);
create index "notes_author_id_idx" on "notes" ("author_id");

-- Migration 0001_init of the schema "app" (SQLite), written by `hex db generate`.
-- It may be edited, for instance to fill a table.

create table "sessions" (
  "id" text not null primary key,
  "member" integer
);
create table "orders" (
  "id" integer not null primary key,
  "owner_session" text,
  "owner_member" integer,
  "status" text not null check ("status" in ('Cart', 'AwaitingPayment', 'Paid', 'Shipped', 'Cancelled', 'Expired', 'RefundDue', 'Refunded')),
  "total" integer not null,
  "charging" integer not null,
  "captured" integer not null,
  "refunded" integer not null
);

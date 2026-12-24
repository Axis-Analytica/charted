// What reading a schema can say. The core (crates/schema/src/lib.rs, MESSAGES) sends each
// message in English with its arguments; these are the same messages, so they're found
// for translation and shown in the user's language.
import type { SchemaMessage } from "../bridge/generated/SchemaMessage";
import { msg } from "../i18n";

export const SCHEMA_MESSAGES = [
  msg("There are no tables here. Paste CREATE TABLE statements, or a list of tables and their columns."),
  msg("The text is too long: charted reads up to 1 MB of schema."),
  msg("charted reads up to %1 tables; the rest were left out."),
  msg("\"%1\" has more than %2 columns; the rest were left out."),
  msg("Messages not shown: %1."),
  msg("This text or comment is never closed, so what follows it wasn't read."),
  msg("The bracket opened here is never closed."),
  msg("charted can't read \"%1\" here; it was left out."),
  msg("Left out, as they don't define tables: %1."),
  msg("The table \"%1\" gets its columns from somewhere else, so it was left out. List its columns instead."),
  msg("\"%1\" isn't a table charted can read the columns of; it was left out."),
  msg("The table \"%1\" has no columns; it was left out."),
  msg("The table \"%1\" is here twice; the second one was left out."),
  msg("\"%1\" has two columns called \"%2\"; the second was left out."),
  msg("The name \"%1\" is too long or has characters charted can't use; it was left out."),
  msg("charted doesn't know the type \"%1\", so \"%2\" is read as text. Change it if that's wrong."),
  msg("\"%1\" has no type here, so it was taken from its name: %2."),
  msg("A comma seems to be missing before \"%1\"; it was read as a column of its own."),
  msg("\"%1\" refers to the table \"%2\", which isn't here; there is no relationship for it."),
  msg("\"%1\" refers to a column that isn't here; there is no relationship for it."),
  msg("The key of %1 has several columns, and a relationship has one; it was left out."),
  msg("\"%1\" refers to its own table, which a relationship can't do; it was left out."),
  msg("\"%1\" is %2 and \"%3\" is %4. Give them the same type to relate them."),
  msg("\"%1\" and \"%2\" are related twice; one was left out."),
  msg("The table \"%1\", which this changes, isn't here."),
  msg("The keys were taken from the columns' names."),
  msg("Relationships suggested by the columns' names: %1. Check them before you go on."),
  msg("Read \"%1\" as the column \"%2\" with the type %3. Put the name in quotes if that's wrong."),
];

/** The types as the messages call them, which are arguments and translated as well. */
export const SCHEMA_TYPES = [
  msg("text"),
  msg("a whole number"),
  msg("a decimal number"),
  msg("a fixed decimal number"),
  msg("true or false"),
  msg("a date"),
  msg("a time"),
  msg("a date and time"),
  msg("a date, time and time zone"),
  msg("binary"),
];

/** A message in the user's language. */
export const messageText = (m: SchemaMessage, t: (s: string, ...args: (string | number)[]) => string): string =>
  t(m.op, ...m.args.map((a, i) => (TYPE_ARGS[m.op]?.includes(i) && SCHEMA_TYPES.includes(a) ? t(a) : a)));

/** Which arguments are types (from 0). */
const TYPE_ARGS: Record<string, number[]> = {
  "\"%1\" has no type here, so it was taken from its name: %2.": [1],
  "\"%1\" is %2 and \"%3\" is %4. Give them the same type to relate them.": [1, 3],
};

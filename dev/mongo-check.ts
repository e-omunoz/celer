// Checks for MongoDB in the interface: the warnings of src/sql.ts on mongosh-style statements, the statement splitter,
// src/mongo.ts (URI, literals, table viewer, changes, completion context), the connection form, the migration from
// DBeaver, the importer's documents and the features per engine:
// node --experimental-strip-types dev/mongo-check.ts
import assert from "node:assert/strict";
import { isMutating, needsProductionConfirm, splitSql, statementAt } from "../src/sql.ts";
import * as m from "../src/mongo.ts";
import { validateConn, visibleFields } from "../src/connForm.ts";
import { connHost } from "../src/connTree.ts";
import { emptyConn } from "../src/types.ts";
import { parseDbeaver } from "../src/migrateParse.ts";
import { importStatements } from "../src/importFormats.ts";
import { FEATURE_SUPPORT, unsupportedReason, isDocumentEngine } from "../src/engineCompat.ts";

const writes = (s: string) => isMutating(s, "mongo");
const confirm = (s: string) => needsProductionConfirm(s, "mongo");

assert.ok(!writes("db.orders.find({ status: 'A' }).sort({ ts: -1 }).limit(5)"));
assert.ok(!writes("db.orders.aggregate([{ $match: {} }, { $group: { _id: '$kind' } }])"));
assert.ok(!writes("db.orders.find({ note: 'call .drop() later' })"), "text inside strings does not count");
assert.ok(!writes("// db.orders.drop()\ndb.orders.find()"), "nor comments");
assert.ok(!writes("db.runCommand({ ping: 1 })"));
assert.ok(writes("db.orders.insertOne({ a: 1 })"));
assert.ok(writes("db.orders.find()\ndb.orders.updateOne({ _id: 1 }, { $set: { a: 2 } })"));
assert.ok(writes("db.orders.aggregate([{ $match: {} }, { $out: 'copy' }])"));
assert.ok(writes("db.getCollection('a b').drop()"));
assert.ok(writes("db.runCommand({ delete: 'orders', deletes: [] })"));
assert.ok(writes("db.dropDatabase()"));
// SQL dialects are untouched.
assert.ok(!isMutating("db.orders.find()", "postgres"));

assert.ok(confirm("db.orders.drop()"));
assert.ok(confirm("db.orders.deleteMany({})"));
assert.ok(confirm("db.orders.updateMany({}, { $set: { a: 1 } })"));
assert.ok(confirm("db.orders.dropIndex('a_1')"));
assert.ok(confirm("db.adminCommand({ shutdown: 1 })"));
assert.ok(!confirm("db.orders.deleteMany({ status: 'old' })"));
assert.ok(!confirm("db.orders.updateOne({ _id: 1 }, { $set: { a: 1 } })"));
assert.ok(!confirm("db.orders.find({})"));

// ---------------------------------------------------------------- splitting, as src-tauri/src/mongo.rs `split`
const parts = (s: string) => splitSql(s, "mongo").map((p) => p.sql);
assert.deepEqual(parts("db.a.find()\ndb.b.find()"), ["db.a.find()", "db.b.find()"]);
assert.deepEqual(parts("db.a.find({})\n  .sort({ x: 1 })\n  .limit(5); db.b.count()"), ["db.a.find({})\n  .sort({ x: 1 })\n  .limit(5)", "db.b.count()"]);
assert.deepEqual(parts("db.a.aggregate([\n  { $match: { s: 'x;y' } },\n  { $limit: 2 }\n])\nshow collections"), ["db.a.aggregate([\n  { $match: { s: 'x;y' } },\n  { $limit: 2 }\n])", "show collections"]);
assert.deepEqual(parts("// comment\ndb.a.find({ n: /a;b/i })"), ["// comment\ndb.a.find({ n: /a;b/i })"]);
assert.deepEqual(parts("db.a.find({},\n{ x: 1 })"), ["db.a.find({},\n{ x: 1 })"]);
assert.equal(statementAt("db.a.find()\ndb.b.find()", 14, "mongo"), "db.b.find()");

// ---------------------------------------------------------------- URI
assert.ok(m.isMongoUri("mongodb+srv://c0.example.net") && m.isMongoUri(" mongodb://h") && !m.isMongoUri("jdbc:mongodb://h"));
assert.equal(m.mongoUriPassword("mongodb://ana:p%40ss@h:27017/app"), "p@ss");
assert.equal(m.mongoUriPassword("mongodb://ana@h/app"), null);
assert.equal(m.withoutMongoUriPassword("mongodb://ana:secret@h1,h2/app?replicaSet=rs0"), "mongodb://ana@h1,h2/app?replicaSet=rs0");
assert.deepEqual(m.mongoUriSummary("mongodb://u@db1:27017,db2/ventas?tls=true"), { host: "db1:27017", database: "ventas" });

// ---------------------------------------------------------------- names and literals
assert.equal(m.collectionRef("orders"), "db.orders");
assert.equal(m.collectionRef("a b"), 'db.getCollection("a b")');
assert.equal(m.collectionRef("stats"), 'db.getCollection("stats")', "a db method name is not a collection property");
assert.equal(m.collectionRef("x", "other"), 'db.getSiblingDB("other").x');
assert.equal(m.fieldKey("total"), "total");
assert.equal(m.fieldKey("a.b"), '"a.b"');
assert.equal(m.mongoLiteral("65f1c2a9e4b0a1b2c3d4e5f6", "objectId"), 'ObjectId("65f1c2a9e4b0a1b2c3d4e5f6")');
assert.equal(m.mongoLiteral("2024-05-01 10:20:30.125", "date"), 'ISODate("2024-05-01T10:20:30.125Z")');
assert.equal(m.mongoLiteral("12", "int"), "12");
assert.equal(m.mongoLiteral("9007199254740993", "long"), 'NumberLong("9007199254740993")');
assert.equal(m.mongoLiteral('{"a":1}', "object"), '{"a":1}');
assert.equal(m.mongoLiteral("x\"y", "string"), '"x\\"y"');
assert.equal(m.typedLiteral("42", "string"), '"42"', "a string field keeps digits as text");
assert.equal(m.typedLiteral("42", "mixed"), "42");
assert.equal(m.typedLiteral('ObjectId("65f1c2a9e4b0a1b2c3d4e5f6")', "string"), 'ObjectId("65f1c2a9e4b0a1b2c3d4e5f6")');
assert.equal(m.typedLiteral("null", "int"), "null");
assert.equal(m.idFilter("65f1c2a9e4b0a1b2c3d4e5f6", "objectId"), '{ _id: ObjectId("65f1c2a9e4b0a1b2c3d4e5f6") }');
assert.equal(m.idFilter("7", "int"), "{ _id: 7 }");

const cols = [{ name: "_id", typeName: "objectId" }, { name: "name", typeName: "string" }, { name: "tags", typeName: "array" }, { name: "n", typeName: "int" }, { name: "at", typeName: "date" }];
const row = ["65f1c2a9e4b0a1b2c3d4e5f6", "Ana", '["a","b"]', "3", "2024-01-02 03:04:05"];
assert.deepEqual(JSON.parse(m.rowJson(cols, row)), { _id: { $oid: "65f1c2a9e4b0a1b2c3d4e5f6" }, name: "Ana", tags: ["a", "b"], n: 3, at: { $date: "2024-01-02T03:04:05Z" } });
assert.ok(!("n" in JSON.parse(m.rowJson(cols, [row[0], "Ana", null, null, null]))), "absent fields are left out");
assert.deepEqual(m.documentValue('{"x":{"y":1}}', "object"), { x: { y: 1 } });
assert.equal(m.prettyJson('{"a":[1,2]}'), '{\n  "a": [\n    1,\n    2\n  ]\n}');
assert.equal(m.prettyJson("hola"), null);

// ---------------------------------------------------------------- table viewer
assert.equal(m.checkObjectText(""), null);
assert.equal(m.checkObjectText('{ estado: "A", n: { $gt: 1 } }'), null);
assert.ok(m.checkObjectText("estado = 'A'"));
assert.ok(m.checkObjectText("{ a: 1 "));
assert.ok(m.checkObjectText("{ a: 1 } }"));
assert.ok(m.checkObjectText("{ $where: 'this.a > 1' }"), "no JavaScript");
assert.equal(m.checkObjectText('{ a: "}" }'), null, "braces inside strings do not count");
const f = (op: string, value = "", extra: Partial<m.MongoColumnFilter> = {}) => ({ col: "name", op, value, value2: "", values: [], enabled: true, ...extra });
assert.equal(m.filterPart(f("eq", "Ana"), "string"), 'name: "Ana"');
assert.equal(m.filterPart(f("gt", "5"), "int"), "name: { $gt: 5 }");
assert.equal(m.filterPart(f("contains", "a.b"), "string"), 'name: { $regex: "a\\\\.b", $options: "i" }');
assert.equal(m.filterPart(f("in", "", { values: ["x", "\u0000NULL"] }), "string"), 'name: { $in: ["x", null] }');
assert.equal(m.filterPart(f("null"), "string"), "name: null");
assert.equal(m.viewFilter("", [], cols), "{}");
assert.equal(m.viewFilter('{ n: 1 }', [], cols), "{ n: 1 }");
assert.equal(m.viewFilter('{ n: 1 }', [f("eq", "Ana")], cols), '{ $and: [{ n: 1 }, { name: "Ana" }] }');
assert.equal(m.viewFilter("", [f("eq", "Ana", { enabled: false })], cols), "{}");
assert.equal(m.viewFind("db.c", "{}", ""), "db.c.find({})");
assert.equal(m.viewFind("db.c", "{ a: 1 }", "{ _id: -1 }"), "db.c.find({ a: 1 }).sort({ _id: -1 })");
assert.equal(m.viewCount('db.getCollection("a b")', ""), 'db.getCollection("a b").countDocuments({})');
assert.equal(m.sortFor("total", true), "{ total: -1 }");

const changes = m.mongoChangeStatements({
  qualified: "db.c",
  gridCols: cols,
  rows: [row, ["65f1c2a9e4b0a1b2c3d4e5f7", "Bea", null, "1", null]],
  edits: { "0:1": "Ana María", "0:3": "4", "1:1": "x" },
  deleted: [1],
  inserts: [[null, "Nuevo", '["z"]', "7", null]],
});
assert.deepEqual(changes, [
  'db.c.deleteOne({ _id: ObjectId("65f1c2a9e4b0a1b2c3d4e5f7") })',
  'db.c.updateOne({ _id: ObjectId("65f1c2a9e4b0a1b2c3d4e5f6") }, { $set: { name: "Ana María", n: 4 } })',
  'db.c.insertOne({ name: "Nuevo", tags: ["z"], n: 7 })',
]);
assert.deepEqual(m.insertManyStatements("db.c", ["{ a: 1 }", "{ a: 2 }", "{ a: 3 }"], 2), ["db.c.insertMany([{ a: 1 }, { a: 2 }])", "db.c.insertMany([{ a: 3 }])"]);
assert.equal(m.templateFor("db.$coll.find({})", "a b"), 'db.getCollection("a b").find({})');

// ---------------------------------------------------------------- completion context
assert.equal(m.mongoCompletionContext("db.").kind, "db");
assert.deepEqual(m.mongoCompletionContext("db.orders.fi"), { kind: "collection", collection: "orders", word: "fi" });
assert.equal(m.mongoCompletionContext('db.getCollection("a b").').collection, "a b");
assert.equal(m.mongoCompletionContext("db.orders.find({}).so").kind, "cursor");
assert.equal(m.mongoCompletionContext("db.orders.find({ $o").kind, "operator");
assert.deepEqual(m.mongoCompletionContext('db.orders.aggregate([{ $group: { _id: "$st'), { kind: "fieldPath", word: "st", collection: "orders" });
assert.deepEqual(m.mongoCompletionContext("db.orders.find({ sta"), { kind: "field", collection: "orders", word: "sta" });
assert.equal(m.mongoCompletionContext("db.orders.find({ a: 'x', ").kind, "field");
// $ operators that fit the place: no pipeline stages inside a find filter.
assert.ok(m.operatorsAt("db.customers.find({age:{$g").includes("$gt") && !m.operatorsAt("db.customers.find({age:{$g").includes("$group"));
assert.ok(m.operatorsAt("db.c.aggregate([{ $g").includes("$group") && !m.operatorsAt("db.c.aggregate([{ $g").includes("$gt"));
assert.ok(m.operatorsAt("db.c.aggregate([{ $match: { age: { $g").includes("$gt"));
assert.ok(m.operatorsAt("db.c.aggregate([{ $group: { _id: null, n: { $s").includes("$sum"));
assert.ok(m.operatorsAt("db.c.updateOne({ a: 1 }, { $s").includes("$set") && !m.operatorsAt("db.c.updateOne({ a: 1 }, { $s").includes("$sum"));
assert.ok(m.operatorsAt("db.c.updateOne({ a: { $g").includes("$gte"));
assert.ok(m.operatorsAt("db.c.find({ $expr: { $g").includes("$gt") && m.operatorsAt("db.c.find({ $expr: { $s").includes("$sum"));

// ---------------------------------------------------------------- connection form
const conn = { ...emptyConn("mongo"), name: "m", host: "localhost" };
assert.equal(conn.port, 27017);
assert.equal(conn.encryption, "disable", "MongoDB starts without TLS (the generic default is required)");
let show = visibleFields(conn);
assert.ok(show.mongoUri && show.host && show.port && show.user && show.database && show.ssh && show.extra && show.encryption);
assert.ok(!validateConn(conn).some((i) => i.level === "error"), "no user is fine on MongoDB");
const uriConn = { ...conn, odbcConnStr: "mongodb+srv://ana:pw@c0.example.net/app" };
show = visibleFields(uriConn);
assert.ok(!show.host && !show.port && !show.extra && !show.encryption && show.user && show.password && show.database && !show.ssh);
assert.ok(show.sshNote);
const moved = validateConn(uriConn).find((i) => i.field === "odbcConnStr");
assert.equal(moved?.fix?.password, "pw");
assert.equal(moved?.fix?.odbcConnStr, "mongodb+srv://ana@c0.example.net/app");
assert.ok(validateConn({ ...conn, odbcConnStr: "jdbc:mongodb://x" }).some((i) => i.field === "odbcConnStr" && i.level === "error"));
assert.ok(validateConn({ ...conn, host: "mongodb://h:1" }).some((i) => i.field === "host" && i.fix?.odbcConnStr === "mongodb://h:1"));

// ---------------------------------------------------------------- migration from DBeaver
const migrated = parseDbeaver({ tool: "dbeaver", project: "General", path: "x", text: JSON.stringify({ connections: {
  a: { provider: "mongodb", driver: "mongodb", name: "Mongo URI", configuration: { url: "mongodb://ana:pw@db1:27017/app?replicaSet=rs0", user: "ana" } },
  b: { provider: "mongodb", driver: "mongo", name: "Mongo campos", configuration: { host: "db2", port: "27018", database: "ventas" } },
} }) });
const [a, b] = migrated.map((c) => c.cfg);
assert.equal(a.kind, "mongo");
assert.equal(a.odbcConnStr, "mongodb://ana@db1:27017/app?replicaSet=rs0", "the password is never copied");
assert.equal(b.kind, "mongo");
assert.deepEqual([b.host, b.port, b.database], ["db2", 27018, "ventas"]);

// ---------------------------------------------------------------- importer
const tcol = (name: string, typeName: string) => ({ name, typeName, nullable: true, primaryKey: false, identity: false, kind: "text" as const });
assert.deepEqual(
  importStatements([["Ana", 3, ""], ["Bea", "x", true]], { qualified: "db.c", columns: [tcol("name", "string"), tcol("n", "int"), tcol("vip", "mixed")], quoted: [], mapping: [0, 1, 2], emptyAsNull: true }, "mongo"),
  ['db.c.insertMany([{ name: "Ana", n: 3 }, { name: "Bea", n: "x", vip: true }])'],
);

// ---------------------------------------------------------------- features per engine
assert.ok(isDocumentEngine("mongo") && !isDocumentEngine("postgres"));
for (const feature of ["er", "schemaCompare", "plan", "sqlGen", "testData", "transactions", "activity"] as const) assert.ok(unsupportedReason(feature, "mongo"), feature);
assert.equal(unsupportedReason("mcp", "mongo"), null);
assert.ok(FEATURE_SUPPORT.transactions.engines.includes("postgres"));

// The explorer names the URI's host, not the hidden «Servidor» default.
assert.equal(connHost({ kind: "mongo", host: "localhost", odbcConnStr: "mongodb+srv://cluster0.example.net/app" }), "cluster0.example.net");
assert.equal(connHost({ kind: "mongo", host: "db1", odbcConnStr: "" }), "db1");
assert.equal(connHost({ kind: "postgres", host: "pg", odbcConnStr: "mongodb://x" }), "pg");

console.log("mongo-check: ok");

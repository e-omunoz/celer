// Checks for the MongoDB helpers of src/sql.ts (warnings on mongosh-style statements):
// node --experimental-strip-types dev/mongo-check.ts
import assert from "node:assert/strict";
import { isMutating, needsProductionConfirm } from "../src/sql.ts";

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
console.log("mongo-check: ok");

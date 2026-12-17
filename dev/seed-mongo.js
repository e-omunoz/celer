// MongoDB test data for the engine tests (src-tauri/src/engine_tests.rs mongo_*): run by `engines.sh seed` with
// mongosh inside the celer-mongo container. Idempotent: each collection is rebuilt only when its count is off.
db = db.getSiblingDB('celer');

if (db.customers.countDocuments({}) !== 3) {
  db.customers.drop();
  db.customers.insertMany([
    { _id: ObjectId('65a1b2c3d4e5f60718293a01'), name: 'Ana', email: 'ana@example.com', age: 31, vip: true,
      address: { city: 'Madrid', zip: '28001' }, tags: ['a', 'b'], since: ISODate('2024-01-31T10:00:00Z') },
    { _id: ObjectId('65a1b2c3d4e5f60718293a02'), name: 'Luis', email: 'luis@example.com', age: 45, vip: false,
      address: { city: 'Sevilla', zip: '41001' }, tags: [], since: ISODate('2023-06-01T00:00:00Z'), balance: NumberDecimal('10.50') },
    { _id: ObjectId('65a1b2c3d4e5f60718293a03'), name: 'Eva', age: NumberLong(28), phone: null, since: ISODate('2025-03-15T08:30:00Z') },
  ]);
  db.customers.createIndex({ email: 1 }, { unique: true, sparse: true });
}

// 200 000 events with nested documents and arrays: paging, cancel and sampling on a big collection.
if (db.events.estimatedDocumentCount() !== 200000) {
  db.events.drop();
  const kinds = ['click', 'view', 'buy', 'login'];
  for (let b = 0; b < 200; b++) {
    const batch = [];
    for (let i = 0; i < 1000; i++) {
      const n = b * 1000 + i;
      batch.push({ _id: n, kind: kinds[n % 4], user: { id: n % 997, country: n % 3 ? 'ES' : 'PT' },
        items: [{ sku: 'S' + (n % 50), qty: (n % 5) + 1 }], score: n / 7, at: new Date(Date.UTC(2026, 0, 1) + n * 60000) });
    }
    db.events.insertMany(batch, { ordered: false });
  }
  db.events.createIndex({ kind: 1, at: -1 });
}

if (!db.getCollectionNames().includes('vip_customers')) {
  db.createView('vip_customers', 'customers', [{ $match: { vip: true } }, { $project: { name: 1, email: 1 } }]);
}

if (!db.getCollectionNames().includes('validated')) {
  db.createCollection('validated', { validator: { $jsonSchema: { bsonType: 'object', required: ['code'], properties: { code: { bsonType: 'string' } } } } });
}
print('mongo seed: customers ' + db.customers.countDocuments({}) + ', events ' + db.events.estimatedDocumentCount());

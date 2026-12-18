const fs = require('fs');
const axios = require('axios');
const { MongoClient } = require('mongodb');
const { Kafka } = require('kafkajs');
const cron = require('node-cron');
const nodemailer = require('nodemailer');

// require('mysql'); fetch('x'); must not count.
const url = 'mongodb://mongo_user:MongoPw123@mongo-ledger.corp.example:27017/ledger_docs';
const pg = 'postgres://reporter:Rep0rt3rPw@pg-ledger.corp.example/ledger_reporting';

cron.schedule('0 2 * * *', async () => {
  const res = await fetch('https://ledger-internal.corp.example/api');
  await axios.get('https://ledger-internal.corp.example/other');
  fs.writeFileSync('/var/ledger/out.json', JSON.stringify(await res.json()));
});

module.exports = { url, pg, MongoClient, Kafka, nodemailer };

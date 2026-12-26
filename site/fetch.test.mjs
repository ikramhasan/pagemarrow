import assert from 'node:assert/strict'
import test from 'node:test'
import { getPage, isPrivate, normalise } from './fetch.mjs'

test('private addresses are recognised', () => {
  for (const ip of [
    '127.0.0.1',
    '10.0.0.1',
    '172.16.3.4',
    '192.168.1.1',
    '169.254.169.254',
    '100.64.0.1',
    '::1',
    'fd00::1',
    'fe80::1',
    '::ffff:127.0.0.1',
  ])
    assert.ok(isPrivate(ip), ip)
  for (const ip of ['8.8.8.8', '1.1.1.1', '2606:4700::1111']) assert.ok(!isPrivate(ip), ip)
})

test('private links are refused before connecting', async () => {
  for (const u of ['http://127.0.0.1/', 'http://[::1]/', 'http://0x7f.1/', 'http://2130706433/'])
    await assert.rejects(getPage(u), /private network/, u)
})

test('links are normalised', () => {
  assert.equal(normalise('example.com/a').href, 'https://example.com/a')
  assert.equal(normalise('https:/example.com').href, 'https://example.com/')
  assert.throws(() => normalise('localhost'), /public link/)
  assert.throws(() => normalise('not a link'))
})

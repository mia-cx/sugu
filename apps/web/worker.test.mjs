import assert from 'node:assert/strict'
import { test } from 'node:test'
import worker from './worker.js'

const get = url => worker.fetch(new Request(url), { ASSETS: { fetch: async () => new Response('page') } })

test('www redirects to the root and keeps the path and query', async () => {
  const response = await get('https://www.sugu.sh/a/b?c=1')
  assert.equal(response.status, 301)
  assert.equal(response.headers.get('location'), 'https://sugu.sh/a/b?c=1')
})

test('only staging stays out of search', async () => {
  assert.equal((await get('https://staging.sugu.sh/')).headers.get('x-robots-tag'), 'noindex')
  assert.equal((await get('https://sugu.sh/')).headers.get('x-robots-tag'), null)
})
// probe

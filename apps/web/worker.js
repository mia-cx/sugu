export default {
  async fetch(request, { ASSETS }) {
    const url = new URL(request.url)
    if (url.hostname === 'www.sugu.sh') {
      url.hostname = 'sugu.sh'
      return Response.redirect(url, 301)
    }
    const response = await ASSETS.fetch(request)
    if (url.hostname !== 'staging.sugu.sh') return response
    const staging = new Response(response.body, response)
    staging.headers.set('X-Robots-Tag', 'noindex')
    return staging
  },
}

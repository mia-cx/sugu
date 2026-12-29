export default {
  fetch(request, { ASSETS }) {
    const url = new URL(request.url)
    if (url.hostname === 'www.sugu.sh') {
      url.hostname = 'sugu.sh'
      return Response.redirect(url, 301)
    }
    return ASSETS.fetch(request)
  },
}

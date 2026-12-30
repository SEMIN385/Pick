// WebView2 can inject document scripts into child frames. Only the app document
// gets a transport. Never pass the invocation secret through page messages.
;(() => {
  const api = window.__TAURI_INTERNALS__
  if (window !== window.top || location.origin !== 'http://tauri.localhost') {
    if (api) Object.freeze(api)
    return
  }
  const key = __INVOKE_KEY__
  Object.defineProperty(api, 'postMessage', {
    value: async ({cmd, callback, error, payload, options}) => {
      let value, destination = error
      try {
        const binary = payload instanceof ArrayBuffer || ArrayBuffer.isView(payload)
        const headers = new Headers(options?.headers)
        headers.set('Content-Type', binary ? 'application/octet-stream' : 'application/json')
        headers.set('Tauri-Callback', callback)
        headers.set('Tauri-Error', error)
        headers.set('Tauri-Invoke-Key', key)
        const response = await fetch(api.convertFileSrc(cmd, 'ipc'), {
          method: 'POST', headers, redirect: 'error',
          body: binary ? payload : JSON.stringify(payload ?? {})
        })
        const mime = response.headers.get('content-type')?.split(';')[0]
        value = mime === 'application/json' ? await response.json()
          : mime === 'text/plain' ? await response.text() : await response.arrayBuffer()
        if (response.headers.get('Tauri-Response') === 'ok') destination = callback
      } catch (e) { value = String(e) }
      api.runCallback(destination, value)
    }
  })
})()

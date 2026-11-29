import type { ComponentChildren } from 'preact'
import { useEffect, useState } from 'preact/hooks'
import type { Provider, SubscriptionState } from '../../shared'

export function SubscriptionLogin({ zh, icon, onConnected }: { zh: boolean; icon: ComponentChildren; onConnected: (provider: Provider) => void }) {
  const [state, setState] = useState<SubscriptionState>({ status: 'disconnected' })
  const [busy, setBusy] = useState(false)
  useEffect(() => {
    let disposed = false
    const refresh = () => window.shun.subscriptionStatus().then(next => { if (!disposed) setState(next) }).catch(() => {})
    void refresh()
    const timer = setInterval(refresh, 1500)
    return () => { disposed = true; clearInterval(timer) }
  }, [])
  async function action(kind: 'login' | 'logout') {
    setBusy(true)
    try { setState(await (kind === 'login' ? window.shun.subscriptionLogin() : window.shun.subscriptionLogout())) }
    catch { setState({ status: 'error', message: zh ? '暂时无法登录，请重试。' : 'Sign-in unavailable. Please try again.' }) }
    finally { setBusy(false) }
  }
  return <div class="subscription-login">
    <div class="subscription-heading">{icon}<div><b>{zh ? 'ChatGPT 订阅' : 'ChatGPT subscription'}</b><small>{state.status === 'connected' ? (zh ? '已登录' : 'Signed in') : (zh ? '使用 ChatGPT 账号' : 'ChatGPT account')}</small></div></div>
    <div class="subscription-content">
    {state.status === 'pending' ? <>
      <p>{state.code ? (zh ? '在浏览器中输入此验证码：' : 'Enter this code in your browser:') : (zh ? '正在准备登录…' : 'Preparing sign-in…')}</p>
      {state.code && <div class="subscription-code"><code>{state.code}</code><button type="button" onClick={() => void navigator.clipboard.writeText(state.code!)}>{zh ? '复制' : 'Copy'}</button></div>}
      {state.url && <button type="button" onClick={() => void window.shun.openExternal(state.url!)}>{zh ? '打开登录页面' : 'Open sign-in page'}</button>}
      <button type="button" disabled={busy} onClick={() => void action('logout')}>{zh ? '取消' : 'Cancel'}</button>
    </> : state.status === 'connected' && state.provider ? <>
      <button type="button" onClick={() => onConnected(state.provider!)}>{zh ? '使用此订阅' : 'Use subscription'}</button>
      <button type="button" disabled={busy} onClick={() => void action('logout')}>{zh ? '退出登录' : 'Sign out'}</button>
    </> : <>
      {state.status === 'error' && <p role="alert">{zh ? '登录未完成，请重试。' : state.message}</p>}
      <button type="button" disabled={busy} onClick={() => void action('login')}>{zh ? '使用 ChatGPT 登录' : 'Sign in with ChatGPT'}</button>
    </>}
    </div>
  </div>
}

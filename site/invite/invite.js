const actions = document.querySelector('#actions');
const openLink = document.querySelector('#open');
const manual = document.querySelector('#manual');
const status = document.querySelector('#status');
let code = '';
function readInvitation() {
  try { code = decodeURIComponent(location.hash.slice(1)); }
  catch { code = ''; }
  const valid = code.startsWith('mycel:') && code.length > 6 && code.length <= 8192 && !/\s/.test(code);
  const legacy = document.querySelector('#legacy');
  actions.hidden = legacy.hidden = document.querySelector('#hint').hidden = !valid;
  manual.hidden = true;
  manual.querySelector('textarea').value = '';
  status.textContent = '';
  if (valid) {
    const target = new URL('mycel-native://invite');
    target.hash = location.hash.slice(1);
    openLink.href = target.href;
    const previous = new URL('mycel://invite');
    previous.hash = target.hash;
    legacy.querySelector('a').href = previous.href;
    document.querySelector('#message').textContent = 'Open Mycel to see who invited you and decide whether to start a chat.';
  } else {
    openLink.removeAttribute('href');
    legacy.querySelector('a').removeAttribute('href');
    code = '';
    document.querySelector('#message').textContent = 'This invitation is incomplete. Ask the person who sent it to share it again.';
  }
}
document.querySelector('#copy').addEventListener('click', async () => {
  if (!code) return;
  try {
    await navigator.clipboard.writeText(code);
    status.textContent = 'Invite code copied.';
  } catch {
    manual.hidden = false;
    const field = manual.querySelector('textarea');
    field.value = code;
    field.focus();
    field.select();
    status.textContent = 'Copy the selected code, then paste it in Mycel.';
  }
});
readInvitation();
window.addEventListener('hashchange', readInvitation);

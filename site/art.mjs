// Art for the Markdown pages, drawn from the app's own elements (design/SCREENS.md,
// design/DESIGN.md §7). The features page asks for a panel with `::art <name>`,
// a white paper for a diagram with `::figure <name> "caption"`. Everything here
// is decorative or captioned, and every colour is a token, through style.css.

// ---------------------------------------------------------------------------
// Glyphs: 16 × 16 strokes, the same meaning as the app's icon tiles.

const glyphs = {
  bookmark: 'M4 2h8v12l-4-3-4 3z',
  people: 'M6 7.5a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5zM1.5 13.5c.6-2.3 2.3-3.5 4.5-3.5s3.9 1.2 4.5 3.5M11 3a2.3 2.3 0 0 1 0 4.4M12.5 10.2c1 .5 1.7 1.6 2 3.3',
  qr: 'M2 2h5v5H2zM9 2h5v5H9zM2 9h5v5H2zM9.5 9.5h1.5v1.5H9.5zM12.5 12.5H14V14h-1.5zM12.5 9.5H14M9.5 13.5h1.5',
  nearby: 'M8 9.5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3zM5.2 10.8a4 4 0 0 1 0-5.6M10.8 5.2a4 4 0 0 1 0 5.6M3.1 12.9a7 7 0 0 1 0-9.8M12.9 3.1a7 7 0 0 1 0 9.8',
  plus: 'M8 3v10M3 8h10',
  globe: 'M8 14.5A6.5 6.5 0 1 0 8 1.5a6.5 6.5 0 0 0 0 13zM1.5 8h13M8 1.5c1.8 1.8 2.7 4 2.7 6.5S9.8 12.7 8 14.5C6.2 12.7 5.3 10.5 5.3 8S6.2 3.3 8 1.5z',
  bluetooth: 'M4.5 5l7 6L8 14V2l3.5 3-7 6',
  info: 'M8 14.5A6.5 6.5 0 1 0 8 1.5a6.5 6.5 0 0 0 0 13zM8 7.2v4.3M8 4.8v.1',
  arrows: 'M2 5.5h11M10.5 3L13 5.5 10.5 8M14 10.5H3M5.5 8L3 10.5 5.5 13',
  server: 'M2.5 2.5h11V7h-11zM2.5 9h11v4.5h-11zM5 4.75h.1M5 11.25h.1',
  moon: 'M13.5 9.5A6 6 0 0 1 6.5 2.5a6 6 0 1 0 7 7z',
  devices: 'M2 3.5h8.5v6.5H2zM1 12.5h10M12 6h3v7.5h-3z',
  key: 'M5.5 10.5a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM8.5 7.5h6M12.5 7.5v2.5M14.5 7.5v2',
  lock: 'M3.5 7.5h9V14h-9zM5.5 7.5V5a2.5 2.5 0 0 1 5 0v2.5',
  shield: 'M8 1.8l5.5 2v4c0 3.2-2.3 5.4-5.5 6.4-3.2-1-5.5-3.2-5.5-6.4v-4zM5.5 8l1.8 1.8 3.5-3.5',
  receipts: 'M1.5 8.5l3 3 6-7M7.5 11.5l6-7.5',
  typing: 'M2 3h12v8.5H6.5L3 14v-2.5H2zM5.5 7.3h.1M8 7.3h.1M10.5 7.3h.1',
  chevron: 'M6 3.5L10.5 8 6 12.5',
  audio: 'M3.2 2.5h2.6l1.2 3-1.6 1.1a8 8 0 0 0 3.9 3.9l1.1-1.6 3 1.2v2.6c0 .7-.5 1.2-1.2 1.2A11.2 11.2 0 0 1 2 3.7c0-.7.5-1.2 1.2-1.2z',
  video: 'M1.5 4.5h9v7h-9zM10.5 7l4-2.5v7l-4-2.5',
  search: 'M7 12a5 5 0 1 0 0-10 5 5 0 0 0 0 10zM10.8 10.8L14 14',
  message: 'M2 3h12v8.5H6.5L3 14v-2.5H2z',
  pencil: 'M10.5 2.5l3 3-8 8h-3v-3z',
  end: 'M2 9.5c3.6-3 8.4-3 12 0l-1.2 2-2.6-.9V8.8a8 8 0 0 0-4.4 0v1.8l-2.6.9z',
  photo: 'M2 3h12v10H2zM2 11l3.5-3.5 3 3 2-2L14 12M10.5 6.2h.1',
};

const glyph = (name, size = 16) =>
  `<svg class="glyph" width="${size}" height="${size}" viewBox="0 0 16 16" aria-hidden="true"><path d="${glyphs[name]}"/></svg>`;

// ---------------------------------------------------------------------------
// App elements.

/** A list row (DESIGN.md §7.11): icon tile, label, optional detail, trailing. */
function row({ icon, label, detail, value, trail = 'chevron', action, avatar, pill }) {
  const lead = icon ? `<span class="ui-tile">${glyph(icon)}</span>` : avatar || '';
  const end =
    trail === 'on' || trail === 'off'
      ? `<span class="ui-toggle${trail === 'on' ? ' on' : ''}"></span>`
      : trail === 'chevron' && !action
        ? `<span class="ui-chevron">${glyph('chevron')}</span>`
        : '';
  return `<li class="ui-row${action ? ' action' : ''}">${lead}<span class="ui-row-text"><span class="ui-row-label">${label}${pill ? ` <span class="ui-pill">${pill}</span>` : ''}</span>${
    detail ? `<span class="ui-row-detail">${detail}</span>` : ''
  }</span>${value ? `<span class="ui-value">${value}</span>` : ''}${end}</li>`;
}

const section = (label, rows, foot = '') =>
  `<div class="ui-section">${label ? `<p class="ui-label">${label}</p>` : ''}<ul class="ui-group">${rows.map(row).join('')}</ul>${
    foot ? `<p class="ui-foot">${foot}</p>` : ''
  }</div>`;

const avatar = (initials, tone, size = '') => `<span class="avatar ${tone}${size ? ' ' + size : ''}">${initials}</span>`;

const ring = (icon, label) => `<span class="ui-ring">${glyph(icon)}<span>${label}</span></span>`;

const bubble = (text, tone, mine) =>
  `<div class="msg${mine ? ' mine' : ''}"><span class="bubble${tone ? ' ' + tone : ''}">${text}</span></div>`;

const voice = (time = '0:14') => `<div class="voice">
  <span class="play"><svg width="12" height="14" viewBox="0 0 12 14"><path d="M1 1.2v11.6c0 .6.7 1 1.2.6l9-5.8c.4-.3.4-1 0-1.3l-9-5.8C1.7.2 1 .6 1 1.2z"/></svg></span>
  <svg class="wave" width="160" height="24" viewBox="0 0 160 24" preserveAspectRatio="xMinYMid meet">${[6, 14, 20, 10, 16, 8, 18, 12, 6, 14, 22, 12, 8, 16, 10, 18, 6, 14, 8, 12, 16, 6, 10]
    .map((h, i) => `<rect x="${i * 7}" y="${12 - h / 2}" width="3" height="${h}" rx="1.5"${i > 10 ? ' opacity=".4"' : ''}/>`)
    .join('')}</svg>
  <span class="voice-time">${time}</span>
</div>`;

const fileCard = (kind, name, state, showProgress = false) => `<div class="file-card">
  <span class="file-kind">${kind}</span>
  <div class="file-text">
    <p class="file-top"><span class="file-name">${name}</span><span class="file-state">${state}</span></p>
    ${showProgress ? '<span class="progress"><span></span></span>' : ''}
  </div>
</div>`;

const chatHead = (av, name, sub, subClass = '') =>
  `<div class="ui-chat-head">${av}<span class="ui-row-text"><span class="ui-row-label">${name}</span><span class="ui-row-detail ${subClass}">${sub}</span></span></div>`;

const panel = (name, body, cols = 2) => `<div class="art art-ui art-${name}${cols === 2 ? ' two' : ''}" aria-hidden="true">${body}</div>`;

// A photo, drawn from the tints: sky, a low sun and a field.
const photo = `<span class="ui-photo"><span class="sun"></span><span class="hill a"></span><span class="hill b"></span></span>`;

export const featureArt = {
  chats: panel(
    'chats',
    `<div class="ui-col">
  <p class="ui-title">Chats</p>
  <ul class="ui-chats">
    <li>${avatar('IR', 'tide', 'small')}<span class="ui-row-text"><span class="ui-top"><span class="chat-name">Ines Rocha</span><span class="chat-time">09:41</span></span><span class="preview">See you at the allotment</span></span></li>
    <li>${avatar('AL', 'mint', 'small')}<span class="ui-row-text"><span class="ui-top"><span class="chat-name">Allotment</span><span class="chat-time">08:15</span></span><span class="preview">Mara: I can do the morning</span></span></li>
    <li>${avatar('JN', 'plum', 'small')}<span class="ui-row-text"><span class="ui-top"><span class="chat-name">Jonas Novak <span class="ui-pill">Request</span></span><span class="chat-time">Yesterday</span></span><span class="preview">Hi, we met at the seed swap</span></span></li>
  </ul>
</div>
<div class="ui-sheet">
  <p class="ui-sheet-head"><span class="ui-cancel">Cancel</span><span>New chat</span><span></span></p>
  <p class="ui-search">${glyph('search')}Find a person</p>
  ${section('', [
    { icon: 'people', label: 'New group chat' },
    { icon: 'qr', label: 'Add someone by code' },
    { icon: 'bookmark', label: 'Message yourself' },
    { icon: 'nearby', label: 'Find people nearby', detail: 'On the same Wi‑Fi or close by' },
  ])}
</div>`,
  ),

  group: panel(
    'group',
    `<div class="ui-col">
  <div class="ui-info-head">${avatar('AL', 'mint')}<p class="ui-info-name">Allotment</p><p class="ui-info-sub">4 people</p></div>
  <div class="ui-rings">${ring('audio', 'Audio')}${ring('video', 'Video')}${ring('search', 'Search')}</div>
  ${section('This chat', [
    { icon: 'pencil', label: 'Rename group chat' },
    { icon: 'server', label: 'Delivery device', value: 'None' },
  ])}
</div>
<div class="ui-col">
  ${section('4 people', [
    { icon: 'plus', label: 'Add people', action: true },
    { avatar: avatar('IR', 'tide', 'tiny'), label: 'Ines Rocha', value: 'Admin', trail: '' },
    { avatar: avatar('TW', 'mint', 'tiny'), label: 'Tobias Weber', trail: '' },
    { avatar: avatar('MK', 'plum', 'tiny'), label: 'Mara Kim', trail: '' },
    { avatar: avatar('SA', 'clay', 'tiny'), label: 'You', value: 'Admin', trail: '' },
  ])}
</div>`,
  ),

  call: panel(
    'call',
    `<div class="ui-call on-black">
  ${avatar('IR', 'tide')}
  <p class="ui-call-name">Ines Rocha</p>
  <p class="ui-call-sub">Audio call · Nearby</p>
  <span class="ui-ring dark">${glyph('message')}<span>Message</span></span>
  <div class="ui-call-buttons">
    <span class="ui-call-button no">${glyph('end', 22)}<span>Decline</span></span>
    <span class="ui-call-button yes">${glyph('audio', 20)}<span>Accept</span></span>
  </div>
</div>
<div class="ui-col ui-thread">
  ${bubble('Running late. Listen to this', 'tide')}
  <div class="msg">${voice('0:14')}</div>
  ${bubble('Calling you now', '', true)}
</div>`,
  ),

  files: panel(
    'files',
    `<div class="ui-col ui-thread">
  <div class="msg"><span class="bubble tide ui-photo-bubble">${photo}</span></div>
  <div class="msg">${fileCard('PDF', 'field-notes.pdf', '31 of 48 MB', true)}</div>
</div>
<div class="ui-col">
  <p class="ui-title small">Shared media and files</p>
  <div class="ui-media">${['tide', 'mint', 'ochre', 'plum', 'clay', 'slate'].map((t) => `<span class="ui-thumb ${t}">${glyph('photo', 18)}</span>`).join('')}</div>
  ${fileCard('PDF', 'field-notes.pdf', '48 MB')}
</div>`,
  ),

  nearby: panel(
    'nearby',
    `<div class="ui-col">
  ${section('', [{ icon: 'nearby', label: 'Find people nearby', detail: 'On the same Wi‑Fi or close by' }])}
  <ul class="nearby-people">
    <li>${avatar('IR', 'tide')}<span class="who">Ines</span></li>
    <li>${avatar('TW', 'mint')}<span class="who">Tobias</span></li>
    <li>${avatar('MK', 'plum')}<span class="who">Mara</span></li>
  </ul>
</div>
<div class="ui-col">
  <div class="ui-info-head">${avatar('IR', 'tide', 'large')}<p class="ui-info-name">Ines Rocha</p><p class="ui-info-sub nearby-line"><span class="nearby-dot"></span><span class="nearby-word">Nearby</span></p></div>
  <div class="ui-rings">${ring('audio', 'Audio')}${ring('video', 'Video')}${ring('search', 'Search')}</div>
</div>`,
  ),

  network: panel(
    'network',
    `<div class="ui-col ui-settings">
  <p class="ui-title small">Settings</p>
  ${section(
    'Network',
    [
      { icon: 'globe', label: 'Reach people over', trail: '' },
      { icon: 'bluetooth', label: 'Nearby Bluetooth', trail: 'on' },
      { icon: 'info', label: 'Network details' },
    ],
    'Local only never uses the internet: the same network, peer‑to‑peer Wi‑Fi and Bluetooth. Changes apply the next time Mycel starts.',
  ).replace('Reach people over</span></span>', 'Reach people over</span></span><span class="ui-segmented"><span class="on">Any network</span><span>Local only</span></span>')}
</div>`,
    1,
  ),

  delivery: panel(
    'delivery',
    `<div class="ui-col ui-thread ui-chat">
  ${chatHead(avatar('IR', 'tide', 'tiny'), 'Ines Rocha', 'No live connection')}
  ${bubble('Seed trays are in the shed', '', true)}
  <p class="ui-status">Waiting to send</p>
  <p class="ui-notice">You can still send messages. Other Mycel devices can pass them along to Ines.</p>
  <p class="ui-composer">Message</p>
</div>
<div class="ui-col">
  ${section('Delivery', [
    { icon: 'arrows', label: 'Help deliver messages for others', trail: 'on' },
    { icon: 'server', label: 'Delivery device', value: 'Spare Mac' },
    { icon: 'moon', label: 'Deliver while Mycel is closed', trail: 'off' },
  ])}
</div>`,
  ),

  privacy: panel(
    'privacy',
    `<div class="ui-col ui-thread">
  <p class="ui-encrypted">${glyph('lock', 12)}End-to-end encrypted. Messages go from device to device.</p>
  ${bubble('Is the shed key still under the blue pot?', 'tide')}
  ${bubble('It is', '', true)}
</div>
<div class="ui-col">
  ${section('Security', [
    { icon: 'shield', label: 'Safety code', value: 'Checked' },
    { icon: 'devices', label: 'Share with my other devices' },
  ])}
  ${section('Privacy', [
    { icon: 'receipts', label: 'Read receipts', trail: 'on' },
    { icon: 'typing', label: 'Show when I’m typing', trail: 'off' },
  ])}
</div>`,
  ),

  devices: panel(
    'devices',
    `<div class="ui-devices">
  ${[
    ['mac', 'Mac'],
    ['iphone', 'iPhone'],
    ['android', 'Android'],
    ['gnome', 'Linux'],
  ]
    .map(
      ([k, label]) => `<div class="ui-device ${k}"><span class="ui-screen"><span class="ui-bar"></span><span class="b theirs"></span><span class="b mine"></span><span class="b theirs short"></span></span><span class="ui-device-name">${label}</span></div>`,
    )
    .join('')}
</div>
${section('Devices and backup', [
  { icon: 'devices', label: 'Linked devices', value: '2' },
  { icon: 'key', label: 'Backup and recovery' },
])}`,
    1,
  ),
};

// ---------------------------------------------------------------------------
// Diagrams for the white papers. Same language as the homepage's paths:
// circles for devices, ochre for nearby links, mint for the internet, accent
// for Mycel itself, dashes for what is carried or missing.

const t = (x, y, text, cls = 'd-text', anchor = 'start') =>
  `<text class="${cls}" x="${x}" y="${y}"${anchor !== 'start' ? ` text-anchor="${anchor}"` : ''}>${text}</text>`;
const lines = (x, y, list, cls = 'd-text', anchor = 'start', lh = 16) =>
  `<text class="${cls}" x="${x}" y="${y}"${anchor !== 'start' ? ` text-anchor="${anchor}"` : ''}>${list
    .map((l, i) => `<tspan x="${x}" dy="${i ? lh : 0}">${l}</tspan>`)
    .join('')}</text>`;
const svg = (name, w, h, body) =>
  `<svg class="diagram-art" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img" aria-labelledby="${name}-caption">${body}</svg>`;

function stack() {
  const W = 632;
  const left = 0;
  const width = 440;
  const bands = [
    ['L7', 'Apps', ['Messaging']],
    ['L6', 'Host', null],
    ['L5', 'SDK and kits', ['The chat data model']],
    ['L4', 'Rules', ['Deterministic checks in WebAssembly']],
    ['L3', 'Data and sync', ['Signed, encrypted envelopes; message feeds,', 'shared documents, files']],
    ['L2', 'Trust', ['Chats as signed member lists, roles, epoch keys']],
    ['L1', 'Identity', ['Device keys, signed contact cards']],
    ['L0', 'Network', ['QUIC connections by public key, local discovery,', 'radio links, the mesh, gateways, store-and-forward']],
  ];
  let y = 0;
  const out = [];
  let coreTop = 0;
  for (const [layer, name, desc] of bands) {
    const h = layer === 'L6' ? 84 : desc && desc.length > 1 ? 50 : 36;
    const core = !['L6', 'L7'].includes(layer);
    if (layer === 'L5') coreTop = y;
    if (layer === 'L6') {
      out.push(t(left + 14, y + 20, `${layer} ${name}`, 'd-label'));
      const bw = (width - 140 - 12) / 2;
      for (const [i, [a, b, c]] of [
        ['Earlier app', 'Tauri, web interface'],
        ['Native apps', 'Mac and iPhone,', 'Android, Linux'],
      ].entries()) {
        const x = left + 140 + i * (bw + 12);
        out.push(`<rect class="d-box" x="${x}" y="${y + 4}" width="${bw}" height="${h - 20}" rx="8"/>`);
        out.push(lines(x + 12, y + 22, [a, b, c].filter(Boolean), 'd-text', 'start', 16).replace('<tspan', '<tspan class="d-strong"'));
        out.push(`<path class="d-arrow" d="M${x + bw / 2} ${y + h - 16}v13m-4-4 4 4 4-4"/>`);
      }
    } else {
      out.push(`<rect class="${core ? 'd-core' : 'd-box'}" x="${left}" y="${y}" width="${width}" height="${h}" rx="8"/>`);
      out.push(t(left + 14, y + (desc.length > 1 ? 22 : 23), `${layer} ${name}`, core ? 'd-label d-on-core' : 'd-label'));
      out.push(lines(left + 140, y + (desc.length > 1 ? 22 : 23), desc, 'd-text', 'start', 16));
    }
    y += h + 6;
  }
  const coreBottom = y - 6;
  // The keeper: the same core, no interface.
  const kx = 488;
  out.push(`<line class="d-rule" x1="464" y1="0" x2="464" y2="${coreBottom}"/>`);
  const ky = coreTop + 40;
  out.push(`<rect class="d-core" x="${kx}" y="${ky}" width="${W - kx}" height="150" rx="8"/>`);
  out.push(t(kx + 14, ky + 26, 'Keeper', 'd-label d-on-core'));
  out.push(lines(kx + 14, ky + 50, ['The same core, no', 'interface; stores and', 'serves ciphertext;', 'untrusted'], 'd-text', 'start', 18));
  out.push(lines(kx, ky + 176, ['Accent marks the shared', 'core, L0–L5, that every', 'host runs on'], 'd-small d-accent', 'start', 15));
  return svg('stack', W, coreBottom, out.join(''));
}

function gateways() {
  const W = 632;
  const yDev = 140;
  const phones = [20, 80, 140];
  const gwL = 226;
  const gwR = 466;
  const phoneR = 604;
  const out = [];
  // One encrypted connection, end to end.
  out.push(`<path class="d-e2e" d="M${phones[0]} ${yDev - 18}V52H${phoneR}V${yDev - 18}"/>`);
  out.push(t((phones[0] + phoneR) / 2, 42, 'one encrypted connection, end to end', 'd-small d-accent', 'middle'));
  // Places.
  out.push(t((phones[0] + gwL) / 2, 84, 'Boston', 'd-label', 'middle'));
  out.push(t((gwR + phoneR) / 2, 84, 'Berlin', 'd-label', 'middle'));
  // Bluetooth hops, dashed ochre.
  for (const [a, b] of [
    [phones[0] + 18, phones[1] - 18],
    [phones[1] + 18, phones[2] - 18],
    [phones[2] + 18, gwL - 30],
    [gwR + 30, phoneR - 18],
  ])
    out.push(`<line class="s-ochre d-dash" x1="${a}" y1="${yDev}" x2="${b}" y2="${yDev}"/>`);
  out.push(t((phones[0] + gwL) / 2, yDev - 26, 'Bluetooth', 'd-small d-ochre', 'middle'));
  out.push(t((gwR + phoneR) / 2, yDev - 26, 'Bluetooth', 'd-small d-ochre', 'middle'));
  // The internet between the gateways, a thick mint band.
  out.push(`<line class="s-mint" x1="${gwL + 34}" y1="${yDev}" x2="${gwR - 34}" y2="${yDev}" stroke-width="10" stroke-linecap="round"/>`);
  out.push(t((gwL + gwR) / 2, yDev - 26, 'internet (QUIC, direct or relayed)', 'd-small d-mint', 'middle'));
  // Devices: phones as circles, the gateway laptops as rounded boxes.
  for (const x of phones) out.push(`<circle class="f-tide" cx="${x}" cy="${yDev}" r="16"/>`);
  out.push(`<circle class="f-plum" cx="${phoneR}" cy="${yDev}" r="16"/>`);
  for (const x of [gwL, gwR]) out.push(`<rect class="d-gateway" x="${x - 26}" y="${yDev - 16}" width="52" height="32" rx="8"/>`);
  out.push(t(phones[1], yDev + 36, 'no internet', 'd-small', 'middle'));
  out.push(t(phoneR, yDev + 36, 'no internet', 'd-small', 'end').replace(`x="${phoneR}"`, `x="${phoneR + 16}"`));
  out.push(t(gwL, yDev + 36, 'gateway', 'd-small', 'middle'));
  out.push(t(gwR, yDev + 36, 'gateway', 'd-small', 'middle'));
  // The record the Boston phone signs, and where it is published.
  const cy = 214;
  out.push(`<path class="d-thin" d="M${phones[0]} ${yDev + 18}V${cy}"/>`);
  out.push(`<rect class="d-card" x="0" y="${cy}" width="262" height="58" rx="10"/>`);
  out.push(lines(14, cy + 24, ['Record signed by the Boston phone:', 'reach me via Boston laptop'], 'd-text', 'start', 18));
  for (const [i, label] of ['Mainline DHT', 'n0 lookup server'].entries()) {
    const by = cy - 4 + i * 38;
    out.push(`<rect class="d-box" x="330" y="${by}" width="136" height="28" rx="7"/>`);
    out.push(t(398, by + 18.5, label, 'd-text', 'middle'));
    out.push(`<path class="d-arrow" d="M266 ${cy + 29}C 296 ${cy + 29}, 300 ${by + 14}, 326 ${by + 14}m-5-4 5 4-5 4"/>`);
  }
  return svg('gateways', W, 282, out.join(''));
}

function epochs() {
  const W = 632;
  const out = [];
  const panelW = 300;
  const key = (cx, cy) =>
    `<g class="d-key"><circle cx="${cx - 12}" cy="${cy}" r="9"/><path d="M${cx - 3} ${cy}h22m-6 0v6m-6-6v5"/></g>`;
  const box = (cx, y, name, gone) =>
    gone
      ? `<rect class="d-gone" x="${cx - 32}" y="${y}" width="64" height="44" rx="9"/>${t(cx, y + 64, name, 'd-small', 'middle')}`
      : `<rect class="d-lockbox" x="${cx - 32}" y="${y}" width="64" height="44" rx="9"/><g class="d-lock"><rect x="${cx - 7}" y="${y + 19}" width="14" height="11" rx="2.5"/><path d="M${cx - 4.5} ${y + 19}v-3a4.5 4.5 0 0 1 9 0v3"/></g>${t(
          cx,
          y + 64,
          name,
          'd-label',
          'middle',
        )}${lines(cx, y + 82, ['sealed with', 'X25519 +', 'ML-KEM-768'], 'd-tiny', 'middle', 13)}`;
  for (const [p, [title, epoch, names]] of [
    ['Before', 'Epoch 1 key', ['Ana', 'Ben', 'Carl']],
    ['After Ana removes Carl', 'Epoch 2 key', ['Ana', 'Ben', null]],
  ].entries()) {
    const x0 = p * (panelW + 32);
    const cx = x0 + panelW / 2;
    out.push(t(x0, 16, title, 'd-label'));
    out.push(key(cx, 58));
    out.push(t(cx, 90, epoch, 'd-text', 'middle'));
    const xs = [x0 + 50, x0 + 150, x0 + 250];
    xs.forEach((bx, i) => {
      const gone = names[i] === null;
      if (!gone) out.push(`<path class="d-thin s-accent" d="M${cx} 100 L${bx} 132"/>`);
      out.push(box(bx, 136, gone ? 'Carl' : names[i], gone));
    });
  }
  out.push(`<line class="d-rule" x1="${panelW + 16}" y1="0" x2="${panelW + 16}" y2="300"/>`);
  out.push(lines(panelW + 32, 278, ['Carl keeps what he could already read.', 'He gets no box for Epoch 2.'], 'd-text', 'start', 17));
  return svg('epochs', W, 302, out.join(''));
}

function simulator() {
  const W = 632;
  const out = [];
  const x0 = 40;
  const pw = 400;
  // The shared link models, a strip down the left.
  out.push(`<rect class="d-box" x="0" y="0" width="28" height="352" rx="8"/>`);
  out.push(`<text class="d-small" transform="translate(18 176) rotate(-90)" text-anchor="middle">Same link models</text>`);
  // Tier 1: real nodes, real time.
  out.push(`<rect class="d-panel" x="${x0}" y="0" width="${pw}" height="150" rx="10"/>`);
  out.push(t(x0 + 16, 26, 'Tier 1: real nodes, real time', 'd-label'));
  out.push(t(x0 + 16, 44, 'Each a full Mycel node: QUIC, mesh, sync, calls', 'd-small'));
  const nodes = [];
  for (let r = 0; r < 2; r++) for (let c = 0; c < 14; c++) nodes.push([x0 + 30 + c * 26 + (r ? 13 : 0), 74 + r * 22]);
  out.push(`<line class="s-ochre d-band" x1="${x0 + 22}" y1="126" x2="${x0 + pw - 22}" y2="126"/>`);
  out.push(t(x0 + pw - 22, 116, 'emulated radios and wires', 'd-small d-ochre', 'end').replace('y="116"', 'y="142"'));
  for (const [x, y] of nodes) out.push(`<path class="d-thin d-faint" d="M${x} ${y + 7}V122"/>`);
  for (const [x, y] of nodes) out.push(`<circle class="d-node" cx="${x}" cy="${y}" r="6"/>`);
  // Tier 2: real routing code, virtual time, on a map of dots.
  const y2 = 166;
  out.push(`<rect class="d-panel" x="${x0}" y="${y2}" width="${pw}" height="186" rx="10"/>`);
  out.push(t(x0 + 16, y2 + 26, 'Tier 2: real routing code, virtual time', 'd-label'));
  // Rough continents as ellipses; dots inside them stand for devices.
  const land = [
    [100, 250, 46, 28], [130, 300, 18, 26], [222, 240, 26, 18], [232, 292, 24, 34], [312, 246, 60, 26], [356, 314, 22, 14],
  ];
  const inLand = (x, y) => land.some(([cx, cy, rx, ry]) => ((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 <= 1);
  const dots = [];
  for (let y = y2 + 48; y < y2 + 176; y += 7) for (let x = x0 + 20; x < x0 + pw - 16; x += 7) if (inLand(x, y)) dots.push(`<circle cx="${x}" cy="${y}" r="1.3"/>`);
  out.push(`<g class="d-dots">${dots.join('')}</g>`);
  const cities = [
    [82, 240], [112, 258], [128, 236], [96, 266], [134, 296], [124, 312], [212, 234], [230, 246], [222, 228], [238, 280], [226, 306], [244, 296],
    [284, 240], [300, 252], [318, 236], [336, 250], [352, 242], [364, 258], [296, 262], [348, 312], [362, 318], [270, 250], [150, 284], [204, 252],
  ];
  const links = [[0, 1], [1, 2], [2, 6], [6, 7], [7, 8], [7, 12], [12, 13], [13, 14], [14, 15], [15, 16], [16, 17], [17, 19], [19, 20], [1, 3], [3, 22], [22, 4], [4, 5], [9, 10], [10, 11], [7, 9], [12, 21], [21, 23], [23, 6], [18, 13]];
  out.push(`<g class="d-links">${links.map(([a, b]) => `<line x1="${cities[a][0]}" y1="${cities[a][1]}" x2="${cities[b][0]}" y2="${cities[b][1]}"/>`).join('')}</g>`);
  out.push(`<g class="d-cities">${cities.map(([x, y]) => `<circle cx="${x}" cy="${y}" r="3.5"/>`).join('')}</g>`);
  out.push(t(x0 + pw - 16, y2 + 26, 'up to 10,003 devices', 'd-small', 'end'));
  out.push(t(x0 + 16, y2 + 174, 'modelled radios, internet, NAT, relays', 'd-small'));
  // The oracle, measured against both tiers.
  const ox = 468;
  out.push(`<path class="d-arrow" d="M${x0 + pw + 4} 75H${ox - 6}m-5-4 5 4-5 4"/>`);
  out.push(`<path class="d-arrow" d="M${x0 + pw + 4} ${y2 + 93}H${ox - 6}m-5-4 5 4-5 4"/>`);
  out.push(`<path class="d-thin" d="M${ox - 6} 75V${y2 + 93}"/>`);
  out.push(`<rect class="d-core" x="${ox}" y="94" width="${W - ox}" height="96" rx="10"/>`);
  out.push(t(ox + 14, 118, 'Oracle', 'd-label d-on-core'));
  out.push(lines(ox + 14, 140, ['Fastest path that was', 'physically possible'], 'd-text', 'start', 17));
  out.push(`<path class="d-arrow" d="M${(ox + W) / 2} 194v38m-4-4 4 4 4-4"/>`);
  out.push(`<rect class="d-box" x="${ox}" y="238" width="${W - ox}" height="40" rx="20"/>`);
  out.push(t((ox + W) / 2, 263, 'achieved ÷ fastest', 'd-label', 'middle'));
  return svg('simulator', W, 352, out.join(''));
}

export const paperFigures = { stack, gateways, epochs, simulator };

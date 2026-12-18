// Apply a reversible study to the known offline Unfold document at pack time.
// Keep its place identities, fixtures, camera, hit tests and return routes.
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'

export function unfold(file) {
  let html = readFileSync(file, 'utf8')
  if (
    createHash('sha256').update(html).digest('hex') !==
      'f74d1480b2610cc1526043fa7c835f68f181e616b4b030a17727e7cfb6707cac'
  ) {
    throw Error('Unfold changed. Check the camera and the readings before repacking.')
  }
  function edit(before, after) {
    if (html.split(before).length !== 2) throw Error('Expected one ' + before)
    html = html.replace(before, () => after)
  }
  html = html.replace(
    /url\(fonts\/(.+?\.woff2)\)/g,
    (_, name) =>
      'url(data:font/woff2;base64,' +
      readFileSync(join(dirname(file), 'fonts', name)).toString('base64') + ')',
  )
  const local = (name) => readFileSync(new URL(name, import.meta.url), 'utf8')
  edit('</style>', local('hour.css') + local('metro.css') + '</style>')
  edit('const floors=', 'const transit=p=>p.e.kind==="meter"||p.e.kind==="talks";const floors=')
  edit(
    'if(!calm&&a>=1){const k=(now/5200+l.ph)%1.7;',
    'if(!metroMode&&!calm&&a>=1){const k=(now/5200+l.ph)%1.7;',
  )
  edit('W<800?3:6', 'W<480?2:W<800?3:6')
  edit(
    'const resize=()=>{W=innerWidth;',
    'const resize=()=>{if(!innerWidth||!innerHeight)return;const place=W>1?here():null,level=place&&transit(place)?floor(place,seen(place).s):1;W=innerWidth;',
  )
  edit('const floors=p=>p.body?', 'const floors=p=>transit(p)?[.75,1]:p.body?')
  edit('enough=p=>p.body?', 'enough=p=>transit(p)?.65:p.body?')
  edit(
    'const u=s/fit(p);return p.body?',
    'const u=s/fit(p);if(transit(p))return near01(.79,.98,u);return p.body?',
  )
  edit(
    'function go(p,then){const was=here(),floor0=ups(was).includes(p)?1:floors(p)[0]',
    'function go(p,then,level){const was=here(),floor0=level??(ups(was).includes(p)?1:floors(p)[0])',
  )
  edit('if(W>1&&said)again()', 'if(W>1&&said)again(place,level)')
  edit('function again(){const h=here(),was=', 'function again(h=here(),level=1){const was=')
  edit('F=p;S=fit(p);tx=', 'F=p;S=fit(p)*level;tx=')
  edit(
    'if(e.target.tagName==="INPUT")return;const h=here()',
    'if(e.target.tagName==="INPUT"&&(!e.target.closest("#metro,#hour")||e.key!=="Escape"))return;const h=here()',
  )
  edit(
    'if(h.up)go(h.up);else out0()',
    'if(!frame.metro.back(h)&&!hour.stepOut(h)){if(h.up)go(h.up);else out0()}',
  )
  edit(
    'const run=()=>o?cross(p):go(p)',
    'const run=()=>o?cross(p):go(p,null,transit(p)?.75:undefined)',
  )
  edit('if(d.h)go(d.h.p);else if', 'if(d.h)visit(d.h.p);else if')
  edit(
    'if(up)tops.push(()=>{g.globalAlpha=1;',
    'if(kind==="talks"&&u>.43&&open<.2)tops.push(()=>frame.metro.show(p,x,y,u,open,now));if(chart&&u>.46&&open<.2)tops.push(()=>hour.plot(p,x,y,mr,u,open,now));else if(up)tops.push(()=>{g.globalAlpha=1;',
  )
  edit('if(name>.08&&', 'if((!chart||u<=.46||open>=.2)&&name>.08&&')
  edit('if(chart){const c=point(p.e,i,x,y,mr);', 'if(chart){const c=plotPoint(p,i,x,y,mr,u);')
  edit('place();paint(false);', 'place();paint(false);hour.endFrame();frame.metro.end();')
  edit('window.study={', local('hour.js') + '\n' + local('metro.js') + '\nwindow.study={')
  edit(
    'requestAnimationFrame(frame);\n</script>',
    `let metroMode=location.hash==="#metro"||document.documentElement.hasAttribute("data-metro");
    function depart(){go(truly(metroMode?"nova/talks":"nova/meter"),null,.75)}
    addEventListener("message",e=>{
      if(parent===window||e.source!==parent||!["metro","hour"].includes(e.data))return
      // Let the restored frame finish its resize before starting the camera.
      metroMode=e.data==="metro";requestAnimationFrame(depart)
    })
    depart();requestAnimationFrame(frame);
</script>`,
  )
  return html
}

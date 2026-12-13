const $ = selector => document.querySelector(selector)
const each = (selector,fn) => document.querySelectorAll(selector).forEach(fn)
const {rev,ms100}=$('main').dataset
const names=['One object per line','128 flat objects','Nested, false projection','Escaped duplicate key','One escaped, 127 flat','8 KiB string','Escape after 4,000 bytes','Unrelated field query']
const data=JSON.parse(ms100).map(([a,b],i)=>({i,a,b,name:names[i],change:b-a}))
const views=['orbit','folio','signal','all']
const number = n => (n/100).toFixed(2)
const signed = n => (n<0?'−':'+') + number(Math.abs(n))
const slow = n => n>0?'slower':'faster'
const dialog=$('dialog')
const positions = new Map()
let view, index, sorted=false, percent=false
const delta = row => percent ? Math.round(row.change*10000/row.a) : row.change
const unit = () => percent?'%':' ms'
const caption = row => number(Math.abs(delta(row))) + unit() + ' ' + slow(row.change)

each('.arrows',node=>{
  node.innerHTML='<span class="count"></span><button aria-label="Previous workload" data-step="-1">←</button><button aria-label="Next workload" data-step="1">→</button>'
})

function plot() {
  const ordered = sorted ? [...data].sort((a,b)=>delta(a)-delta(b)) : data
  const extent=Math.max(...data.map(row=>Math.abs(delta(row))))
  function bar(row,pair=false){
    const change=pair?row.change:delta(row)
    const val=pair?['','Flat','Nested'][row.i]:row.name
    const label=row.name+', Paired '+number(row.a)+' milliseconds, Shared '+number(row.b)+' milliseconds, '+(pair?number(Math.abs(change))+' milliseconds '+slow(change):caption(row))
    return '<button class="row" data-index="'+row.i+'" aria-label="'+label+'">'+
      '<span>'+val+'</span><span class="track"><i class="trace" data-slow="'+(change>0)+'" style="--extent:'+
      (46*Math.abs(change)/(pair?253:extent))+'%"></i></span>'+
      (pair?'':'<span>'+number(row.a)+'</span><span>'+number(row.b)+'</span>')+
      '<span data-slow="'+(change>0)+'">'+signed(change)+(pair?'':unit())+'</span></button>'
  }
  $('#chart').innerHTML='<div class="row headline"><span>Workload</span><span>Faster<i>0</i>Slower</span><span>Paired ms</span><span>Shared ms</span><span>Change</span></div>'+
     ordered.map(row=>bar(row)).join('')
  $('#pair').innerHTML=bar(data[1],true)+bar(data[2],true)
  $('#sort').textContent=sorted?'Source order':'Sort by change ↑'
  $('#unit').textContent=percent?'Show ms':'Show %'
}
function render(){
  const [name,choice,display=''] = location.hash.slice(1).split('/')
  const byDelta=display.includes('s'), relative=display.includes('p')
  if (sorted!==byDelta || percent!==relative) {
    sorted=byDelta
    percent=relative
    plot()
  }
  const scroll = $('#sheets').scrollHeight>$('#sheets').clientHeight ? $('#sheets') : document.scrollingElement
  const next=views.includes(name)?name:'orbit'
  if (view && view!==next) positions.set(view,scroll.scrollTop)
  const switched=view!==next
  view=next
  index=/^[1-8]$/.test(choice)?Number(choice)-1:2
  const row=data[index]
  each('section', section=>section.hidden=view!=='all' && view!==section.id)
  $('#sheets').classList.toggle('compare',view==='all')
  each('[data-view]',b=>b.setAttribute('aria-pressed',b.dataset.view===view))
  each('[data-index]',b=>b.setAttribute('aria-pressed',Number(b.dataset.index)===index))
  each('[data-label]',node=>node.textContent=row.name)
  each('[data-delta]',node=>{
    node.textContent=node.closest('#signal')?caption(row):number(Math.abs(row.change))+' ms '+slow(row.change)
    node.dataset.slow=row.change>0
  })
  each('.count',node=>node.textContent='Case 0'+(index+1)+' / 08')
  each('.measures',node=>node.innerHTML='<div><small>Paired</small><b>'+number(row.a)+' ms</b></div><div><small>Shared</small><b>'+number(row.b)+' ms</b></div>')
  $('.sr').textContent=row.name+', Shared is '+number(Math.abs(row.change))+' milliseconds '+slow(row.change)+' than Paired'
  if(switched) scroll.scrollTop=positions.get(view)||0
}
function select(v,i,order=sorted,relative=percent) {
  const display = (order?'s':'') + (relative?'p':'')
  location.hash = v+'/'+(1+(i+8)%8)+(display?'/'+display:'')
}
function inspect(which) {
  const row=data[index]
  const detail={
    row:[row.name, 'Median time from Enter to a settled page. Paired took '+number(row.a)+' ms. Shared took '+number(row.b)+' ms. Shared CPU time is unavailable.', 'membership.md#L'+(54+index)],
    r51:['The compiler trial','On 128 hits, a static ARM64 kernel approached the installed kernel’s time. The cost of a settled terminal page remained an open question.','compiler.md#experiment-r51'],
    r52:['Back to the reader','Eight workloads, six implementations and six rounds in the terminal. Every observation here compares Shared with Paired. Medians do not guarantee worst-case latency.','membership.md#experiment-r52'],
    d42:['Keep the portable walk','The probe won on some flat arrays and lost on irregular inputs. Reopen the decision after a mixed workload win that includes cancellation and refusal costs.','decisions.md#L631-L644'],
    help:['Keyboard guide','1 Orbit · 2 Folio · 3 Signal · 0 Compare.\n\n[ and ] move through workloads in source order. H hides or restores controls. T reverses the themes. C inspects the selected source. Escape closes this panel.\n\nThe space map is illustrative. The measurements come from R52.']
  }[which]
  $('#reference').textContent=which==='help'?'Review controls':(which==='row'?'R52 · Row '+(54+index):which.toUpperCase())+' / '+rev.slice(0,7)
  $('#title').textContent=detail[0]
  $('#body').replaceChildren(...detail[1].split('\n\n').map(s=>{ const p=document.createElement('p');p.textContent=s;return p }))
  $('#original').hidden=!detail[2]
  if(detail[2]) $('#original').href='https://github.com/tomWhiting/qat/blob/'+rev+'/docs/'+(which==='d42'?'':'research/')+detail[2]
  dialog.showModal()
}
function toggleDock(){
  const sheet=$('#sheets')
  const top=sheet.scrollTop+window.scrollY
  $('#dock').hidden=!$('#dock').hidden
  $('#show').hidden=!$('#dock').hidden
  if($('#dock').hidden) $('#show').focus()
  else $('[data-view][aria-pressed=true]').focus()
  if (sheet.scrollHeight>sheet.clientHeight) sheet.scrollTop=top
  else window.scrollTo(0,top)
}
function themes(){
  each('section',section=>section.classList.toggle('night'))
  paintSky()
}
document.addEventListener('click',e=>{
  const button=e.target.closest('button')
  if(!button) return
  const d=button.dataset
  if(d.view) select(d.view,index)
  if(d.index && !d.view) select(view,Number(d.index))
  if(d.step) select(view,index+Number(d.step))
  if(d.open) inspect(d.open)
})
$('#sort').onclick=()=>select(view,index,!sorted)
$('#unit').onclick=()=>select(view,index,sorted,!percent)
$('#help').onclick=()=>inspect('help')
$('#close').onclick=()=>dialog.close()
$('#theme').onclick=themes
$('#hide').onclick=$('#show').onclick=toggleDock
addEventListener('keydown',e=>{
  if(e.altKey||e.ctrlKey||e.metaKey||dialog.open) return
  const k=e.key.toLowerCase()
  if(['1','2','3','0'].includes(k)) select(views[k==='0'?3:Number(k)-1],index)
  if(k==='['||k===']') select(view,index+(k===']'?1:-1))
  if(k==='h') toggleDock()
  if(k==='t') themes()
  if(k==='?') inspect('help')
  if(k==='c') inspect('row')
})
history.scrollRestoration='manual'
addEventListener('hashchange',render)
const resize = new ResizeObserver(paintSky)
resize.observe($('canvas'))
resize.observe($('.cosmos'))
plot()
render()

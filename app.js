const $ = selector => document.querySelector(selector);
let metric = 0, tool = 0, project = '';
const number = n => n.toLocaleString('en-US', {maximumFractionDigits:2});
const METRICS = [
  {index:0, median:35.026, n:992, unit:' s', percent:false, label:'faster compilation', more:'longer compilation'},
  {index:1, median:76.41, n:995, unit:' s', percent:false, label:'faster full builds', more:'longer full build'},
  {index:2, median:64.40, n:995, unit:' s', percent:true, label:'less CPU time', more:'more CPU time'},
  {index:7, median:87.597, n:992, unit:' MiB', percent:true, label:'less peak memory', more:'more peak memory'},
  {index:8, median:55.375, n:987, unit:' MiB', percent:true, label:'less heap allocated', more:'more heap allocated'},
  {index:10, median:59.159, n:992, unit:' ms', percent:true, label:'shorter GC pauses', more:'longer GC pauses'}
];
const pair = (row, m) => row ? row[METRICS[m].index] : [100, METRICS[m].median];
function benchmark() {
  const meta = METRICS[metric];
  const row = projects[project];
  const values = pair(row, metric);
  const [java,merapi] = values || [1,1];
  const ratio = merapi/java;
  const unit = row ? meta.unit : '%';
  const diff = (ratio-1)*100;
  $('#factor').textContent = meta.percent || diff >= 0 ? number(Math.abs(diff))+'%' : number(1/ratio)+'×';
  $('#factor').classList.toggle('long',$('#factor').textContent.length>7);
  $('#caption').textContent = !diff ? (metric >= 3 ? 'same memory profile as javac' : 'same time as javac') : diff < 0 ? meta.label : meta.more;
  $('#bar').style.width = Math.min(100,ratio*100)+'%';
  $('#baseline').style.width = Math.min(100,100/ratio)+'%';
  $('#percent').textContent = number(merapi)+unit;
  $('#javaTime').textContent = number(java)+unit;
  $('#project').textContent = project || 'Explore 992 projects';
  $('#clear').hidden = !row;
  $('#method').textContent = row ? [row[3]===row[4] ? `${number(row[3])} classes` : `Classes: ${row[3]} javac / ${row[4]} Merapi`,row[5]?'Download delays detected':'',!row[6]?'Build inputs or outputs differ':''].filter(Boolean).join(' · ') : (metric === 3 || metric === 4 ? `Median relative memory · ${meta.n} projects` : `Median relative time · ${meta.n} projects`) + ' · Dec 19, 2026';
  if (!values) {
    $('#factor').textContent = 'N/A';
    $('#caption').textContent = 'No Merapi GC recorded';
    $('#percent').textContent = $('#javaTime').textContent = '—';
    $('#bar').style.width = $('#baseline').style.width = '0%';
  }
}
const finder = $('#finder');
const names = Object.keys(projects);
function search() {
  const term = $('#query').value.toLowerCase().trim();
  const list = $('#matches');
  list.replaceChildren();
  const featured = ['ApacheCommonsLang','DSpace','Guava','JacksonCore','MavenSurefire','Netty','ShardingSphere'];
  const results = term ? names.filter(n=>n.toLowerCase().includes(term)) : [...featured,...names.filter(n=>!featured.includes(n))];
  const info = document.createElement('p');
  info.textContent = results.length ? `${results.length} projects · ${$('#metrics [aria-pressed=true]').textContent} · javac / Merapi` : 'No matches. Try another project name.';
  list.append(info);
  for (const name of results) {
    const item = document.createElement('button');
    const times = document.createElement('small');
    times.textContent = pair(projects[name], metric)?.map(v=>number(v)+METRICS[metric].unit).join(' / ') ?? 'No GC estimate';
    item.append(name,times);
    item.onclick = () => { project=name; benchmark(); finder.close(); };
    list.append(item);
  }
  list.scrollTop = 0;
}
$('#choose').onclick = () => { $('#query').value=''; search(); finder.showModal(); $('#query').focus(); };
$('#query').oninput = search;
$('#query').onkeydown = event => {
  if(event.key==='Enter') $('#matches button')?.click();
  if(event.key==='ArrowDown'){event.preventDefault();$('#matches button')?.focus();}
};
$('#clear').onclick = () => {project='';benchmark();$('#choose').focus();};
finder.onclick = event => {if(event.target===finder && event.clientY<finder.getBoundingClientRect().top) finder.close();};
const samples = [
  [['Current build','javac -Xlint -Werror -d out @sources.txt'],['With Merapi','merapi --mode=javac -Xlint -Werror -d out @sources.txt']],
  [['Use four workers','merapi --jobs=4 -d out @sources.txt'],['Inspect compilation phases','merapi --times -d out @sources.txt']],
  [['Target Java 17','merapi --release 17 -d out @sources.txt'],['Run on your JVM','java -cp out com.example.Main']],
  [['Enable annotation processing','merapi -proc:full -processorpath lib/processor.jar -d out @sources.txt'],['Inspect generated classes','javap -classpath out com.example.Main']]
];
const features = document.querySelectorAll('.features button');
features.forEach((button,index)=>button.onclick=()=>{
  features.forEach(b=>{b.setAttribute('aria-pressed',String(b===button));b.nextElementSibling.hidden=b!==button;});
  const pane=$('#sample');
  pane.replaceChildren();
  for(const [label,line] of samples[index]){
    const title=document.createElement('span'),cmd=document.createElement('b');
    title.textContent='# '+label;
    cmd.textContent='$ '+line.split(' ')[0];
    pane.append(title,cmd,line.slice(line.indexOf(' '))+'\n');
  }
});
features[0].click();
const menu = $('#menu');
const toggle = open => {
  menu.setAttribute('aria-expanded',String(open));
  $('#nav').classList.toggle('open',open);
};
menu.onclick=()=>toggle(menu.getAttribute('aria-expanded')!=='true');
$('#nav').onclick=()=>toggle(false);
document.addEventListener('keydown',e=>{if(e.key==='Escape')toggle(false);});
const examples = [
`merapi --version
merapi --mode=javac --times -d out @sources.txt`,
`<plugin>
  <groupId>org.apache.maven.plugins</groupId>
  <artifactId>maven-compiler-plugin</artifactId>
  <version>3.15.0</version>
  <configuration>
    <compilerId>merapi</compilerId>
  </configuration>
  <dependencies>
    <dependency>
      <groupId>io.github.roisoleil</groupId>
      <artifactId>merapi-maven</artifactId>
      <version>0.1.0</version>
    </dependency>
  </dependencies>
</plugin>`,
`tasks.withType<JavaCompile>().configureEach {
    options.isFork = true
    options.forkOptions.javaHome =
        file(System.getProperty("user.home") + "/merapi-jdk")
}`];
let reset;
function setup() {
  clearTimeout(reset);
  $('#copy').textContent = 'Copy';
  $('#hint').textContent = [
    'List your .java files in sources.txt, one path per line. --times reports the duration of each phase.',
    'On JDK 21+, install the JAR from the latest archive, then add this plugin to pom.xml.',
    'On Linux or macOS, create a Merapi JDK, then add this snippet to build.gradle.kts.'
  ][tool];
  $('#snippet').textContent = examples[tool];
  $('#guide').href = 'https://github.com/RoiSoleil/merapi#use-'+['from-the-command-line','with-maven','with-gradle'][tool];
  let command = $('#prepare');
  if (command) command.remove();
  if (tool) {
    command = document.createElement('pre');
    command.id = 'prepare';
    const code = document.createElement('code');
    code.textContent = tool === 1 ? 'mvn install:install-file -Dfile=/path/to/merapi/lib/merapi-maven.jar' : '/path/to/merapi/merapi-jdk.sh /path/to/merapi/merapi "$JAVA_HOME" ~/merapi-jdk';
    command.append(code);
    $('#hint').after(command);
    $('#copy').textContent = 'Copy '+(tool===1?'XML':'KTS');
  }
}
for (const id of ['metrics','tools']) {
  const buttons = [...document.querySelectorAll(`#${id} button`)];
  buttons.forEach((button,index) => button.onclick = () => {
    buttons.forEach(b => b.setAttribute('aria-pressed',String(b===button)));
    if (id === 'metrics') { metric = index; benchmark(); }
    else { tool = index; setup(); }
  });
}
$('#copy').onclick = async () => {
  try {
    await navigator.clipboard.writeText(examples[tool]);
    $('#copy').textContent = 'Copied ✓';
  } catch {
    const range = document.createRange();
    range.selectNodeContents($('#snippet'));
    const selection = window.getSelection();
    selection.removeAllRanges();
    selection.addRange(range);
    $('#copy').textContent = 'Selected';
  }
  clearTimeout(reset);
  reset = setTimeout(setup,2200);
};
const modal = $('#movie'), video = $('video');
$('#play').onclick = () => {
  $('#full').hidden = false;
  video.src = 'assets/demo.mp4';
  modal.showModal();
  video.play().catch(() => {});
};
$('#full').onclick = () => {
  $('#full').hidden = true;
  video.src = 'assets/merapi-promo.mp4';
  video.play().catch(() => {});
};
$('#watch').onclick=()=>{modal.showModal();$('#full').click();};
modal.onclose = () => video.pause();
modal.onclick = event => { if (event.target === modal) modal.close(); };
benchmark();
setup();
const canvas=$('#embers'),ctx=canvas.getContext('2d');
const sparks=Array.from({length:110},()=>[Math.random(),Math.random(),Math.random(),Math.random()]);
const reduce=matchMedia('(prefers-reduced-motion: reduce)');
let frame,visible=false;
function draw(time){
  ctx.clearRect(0,0,1080,768);
  for(const [a,b,c,d] of sparks){
    const t=(time*(.00014+.00018*a)+c)%1;
    const x=557+(b-.5)*(113+310*t)+17*Math.sin(6*t+20*d);
    const y=198-168*t+(a-.5)*25;
    ctx.fillStyle=`rgba(255,${110+120*b},${50+65*d},${Math.sin(Math.PI*t)*.95})`;
    ctx.beginPath();ctx.arc(x,y,.6+1.6*d,0,Math.PI*2);ctx.fill();
  }
  frame=requestAnimationFrame(draw);
}
function motion(){
  cancelAnimationFrame(frame);
  if(!reduce.matches && visible && !document.hidden) frame=requestAnimationFrame(draw);
  else ctx.clearRect(0,0,1080,768);
}
new IntersectionObserver(([entry])=>{visible=entry.isIntersecting;motion();}).observe(canvas);
reduce.addEventListener('change',motion);
document.addEventListener('visibilitychange',motion);

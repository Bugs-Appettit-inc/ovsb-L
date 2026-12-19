#!/usr/bin/env python3
import subprocess,time,statistics,pathlib,json,math,hashlib,csv
from PIL import Image,ImageDraw,ImageFont
ROOT=pathlib.Path(__file__).resolve().parents[1]
OUT=pathlib.Path.home()/"workspace/your_files/ovsb-l-qemu";OUT.mkdir(parents=True,exist_ok=True)
BUILD=ROOT/'build/bench-visual';BUILD.mkdir(parents=True,exist_ok=True)
def timed(cmd):
    t=time.perf_counter();r=subprocess.run(cmd,check=True,capture_output=True,text=True);return (time.perf_counter()-t)*1000,r
compile_ms=[]
for _ in range(5):
    ms,_=timed(['python3',str(ROOT/'ovsb_l.py'),'emit-c',str(ROOT/'examples/ball_visual.ovsb'),'--profile','frame','--out',str(BUILD/'ball_visual.c')]);compile_ms.append(ms)
gcc_ms,_=timed(['gcc','-O2','-std=c11','-o',str(BUILD/'ball_visual'),str(BUILD/'ball_visual.c')])
run_ms=[];out=''
for _ in range(10):
    ms,r=timed([str(BUILD/'ball_visual')]);run_ms.append(ms);out=r.stdout
rows=[]
for line in out.strip().splitlines():
    a=line.split(',');rows.append({'frame':int(a[0]),'x':float(a[1]),'y':float(a[2]),'vx':float(a[3]),'vy':float(a[4]),'bounces':int(a[5]),'grounded':int(a[6])})
assert len(rows)==600 and rows[-1]['frame']==599
with open(OUT/'ball-frames.csv','w',newline='') as f:
    w=csv.DictWriter(f,fieldnames=rows[0].keys());w.writeheader();w.writerows(rows)
# Renderizacao host a partir dos estados reais emitidos pelo binario ovsb-L.
W,H,S=160,120,4;VERT=32
frames_dir=BUILD/'frames';frames_dir.mkdir(exist_ok=True)
for old in frames_dir.glob('*.png'):old.unlink()
font=ImageFont.load_default()
def vertices(r):
    return [(r['x']+8*math.cos(2*math.pi*i/VERT),r['y']+8*math.sin(2*math.pi*i/VERT)) for i in range(VERT)]
render_t=time.perf_counter();sample={}
for idx,r in enumerate(rows):
    im=Image.new('RGB',(W*S,H*S),(8,12,24));d=ImageDraw.Draw(im)
    for gx in range(0,W,16):d.line([(gx*S,0),(gx*S,H*S)],fill=(25,35,58))
    for gy in range(0,H,16):d.line([(0,gy*S),(W*S,gy*S)],fill=(25,35,58))
    d.rectangle([0,(H-2)*S,W*S,H*S],fill=(45,90,70))
    trail=rows[max(0,idx-45):idx+1]
    if len(trail)>1:d.line([(q['x']*S,q['y']*S) for q in trail],fill=(70,140,255),width=2)
    vs=[(x*S,y*S) for x,y in vertices(r)]
    d.polygon(vs,fill=(245,180,40),outline=(255,240,180),width=2)
    d.line([(r['x']*S,r['y']*S),((r['x']+r['vx']*.18)*S,(r['y']+r['vy']*.18)*S)],fill=(255,80,80),width=3)
    d.rectangle([8,8,300,58],fill=(0,0,0))
    d.text((14,12),f"ovsb-L ball frame {r['frame']}/599 60 FPS sim",fill=(255,255,255),font=font)
    d.text((14,30),f"x={r['x']:.2f} y={r['y']:.2f} vx={r['vx']:.2f} vy={r['vy']:.2f} bounces={r['bounces']}",fill=(180,220,255),font=font)
    im.save(frames_dir/f'{idx:04d}.png')
    if idx in (0,60,180,360,599):sample[idx]=im.copy()
render_ms=(time.perf_counter()-render_t)*1000
for idx,im in sample.items():im.save(OUT/f'ball-frame-{idx:04d}.png')
sheet=Image.new('RGB',(W*S,((H*S)//2)*3),(0,0,0))
for j,idx in enumerate((0,60,180,360,599)):
    im=sample[idx].resize((W*S//2,H*S//2));sheet.paste(im,((j%2)*(W*S//2),(j//2)*(H*S//2)))
sheet.save(OUT/'ball-contact-sheet.png')
video=OUT/'ball-benchmark.mp4'
subprocess.run(['ffmpeg','-y','-loglevel','error','-framerate','60','-i',str(frames_dir/'%04d.png'),'-c:v','libx264','-pix_fmt','yuv420p','-r','60',str(video)],check=True)
probe=subprocess.run(['ffprobe','-v','error','-show_entries','format=duration,size','-show_entries','stream=width,height,r_frame_rate,nb_frames,codec_name','-of','json',str(video)],check=True,capture_output=True,text=True)
disk_pixels=sum(1 for yy in range(-8,9) for xx in range(-8,9) if xx*xx+yy*yy<=64)
metrics={
 'credits':'bugsappetit','frames':600,'sim_fps_target':60,'dt_s':0.0167,'duration_sim_s':600*0.0167,
 'compile_ovsb_ms':compile_ms,'compile_ovsb_median_ms':statistics.median(compile_ms),'gcc_ms':gcc_ms,
 'run_with_csv_print_ms':run_ms,'run_median_ms':statistics.median(run_ms),
 'host_compute_fps_median_including_print':600/(statistics.median(run_ms)/1000),
 'render_host_ms_600_frames':render_ms,'render_host_fps':600/(render_ms/1000),
 'framebuffer':{'w':W,'h':H,'pixels':W*H,'bytes_rgba':W*H*4},
 'geometry':{'vertices_per_frame':VERT,'triangles_fan_per_frame':VERT-2,'vertex_transforms_total':VERT*600,'triangle_instances_total':(VERT-2)*600,'disk_raster_pixels_r8':disk_pixels},
 'physics':{'gravity_px_s2':220,'restitution':0.82,'friction_bounce':0.985,'radius_px':8,'final':rows[-1],'max_speed_px_s':max(math.hypot(r['vx'],r['vy']) for r in rows)},
 'samples':{str(k):rows[k] for k in (0,60,180,360,599)},
 'sample_vertices_frame_60':vertices(rows[60]),
 'video':str(video),'video_bytes':video.stat().st_size,'video_sha256':hashlib.sha256(video.read_bytes()).hexdigest(),'ffprobe':json.loads(probe.stdout),
 'note':'Video renderizado no host a partir dos 600 estados emitidos pelo binario gerado do fonte ovsb-L; QEMU OS e prova separada bare-metal.'
}
(OUT/'ball-metrics.json').write_text(json.dumps(metrics,indent=2,ensure_ascii=False))
print(json.dumps(metrics,indent=2,ensure_ascii=False))

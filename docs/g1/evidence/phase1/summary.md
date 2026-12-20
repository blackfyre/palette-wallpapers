# G1 evidence summary

- Records: 465 from 13 files. Malformed lines skipped: 0.
- Time span (unix ms): 1797796508183 to 1797797272980.

## g1-agent-phase1 (pid None)

- Log: `g1-agent-phase1-1797796508181-781164.jsonl`
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | step | `{"detail":{"kernel":"7.3.8-200.fc44.x86_64"},"step":"start"}` |
| 227 | step | `{"detail":"auto adapter, timer pace, 60 s","step":"R6.1"}` |
| 60247 | step | `{"detail":{"code":0},"step":"R6.1-exit"}` |
| 60248 | step | `{"detail":"auto adapter, frame-callback pace, 10 s","step":"R6.1-callback"}` |
| 70256 | step | `{"detail":{"code":0},"step":"R6.1-callback-exit"}` |
| 70257 | step | `{"detail":"llvmpipe adapter, timer pace, 10 s","step":"R6.2"}` |
| 80284 | step | `{"detail":{"code":0},"step":"R6.2-exit"}` |
| 80285 | step | `{"detail":null,"step":"R6.4-INT"}` |
| 84292 | step | `{"detail":{"code":0,"signal":"INT"},"step":"probe-exit"}` |
| 84293 | step | `{"detail":null,"step":"R6.4-TERM"}` |
| 88300 | step | `{"detail":{"code":0,"signal":"TERM"},"step":"probe-exit"}` |
| 88301 | step | `{"detail":"probe running during DP-1 changes","step":"R6.5-R6.7"}` |
| 91356 | step | `{"detail":"pass","step":"R6.5-scale-1.25-test"}` |
| 91372 | step | `{"detail":"--refresh 59.973 --scale 1.25","step":"R6.5-scale-1.25-apply"}` |
| 96394 | step | `{"detail":"pass","step":"R6.5-scale-1.5-test"}` |
| 96404 | step | `{"detail":"--refresh 59.973 --scale 1.5","step":"R6.5-scale-1.5-apply"}` |
| 101427 | step | `{"detail":"pass","step":"R6.5-scale-1-test"}` |
| 101439 | step | `{"detail":"--refresh 59.973 --scale 1","step":"R6.5-scale-1-apply"}` |
| 106450 | step | `{"detail":"pass","step":"R6.6-refresh-143.975-test"}` |
| 106457 | step | `{"detail":"--refresh 143.975 --scale 1","step":"R6.6-refresh-143.975-apply"}` |
| 111468 | step | `{"detail":"pass","step":"R6.6-refresh-59.973-test"}` |
| 111476 | step | `{"detail":"--refresh 59.973 --scale 1","step":"R6.6-refresh-59.973-apply"}` |
| 116520 | step | `{"detail":"pass","step":"R6.7-rotate90-test"}` |
| 116545 | step | `{"detail":"--refresh 59.973 --scale 1 --transform rotate90","step":"R6.7-rotate90-apply"}` |
| 121564 | step | `{"detail":"pass","step":"R6.7-normal-test"}` |
| 121574 | step | `{"detail":"--refresh 59.973 --scale 1 --transform normal","step":"R6.7-normal-apply"}` |
| 126632 | step | `{"detail":{"code":0,"signal":"INT"},"step":"probe-exit"}` |
| 126642 | step | `{"detail":"1","step":"restored"}` |
| 126872 | step | `{"detail":null,"step":"end"}` |

## g1-layer-probe (pid 781225)

- Log: `g1-layer-probe-1797796508411-781225.jsonl`
- Started: 1797796508411 ms, args ["--output","DP-1","--adapter","auto","--fps","30","--pace","timer","--duration","60"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 30, min 29, max 30 over 61 samples; 1770 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--adapter","auto","--fps","30","--pace","timer","--duration","60"],"build_commit":"unknown","exe":"~/orca/workspaces/palette-wallpapers/weakfish/spikes/g1/target/release/g1-layer-probe","ex...` |
| 0 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 0 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 0 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 0 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 0 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 34 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 51 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 60013 | duration_elapsed | `{"seconds":60}` |
| 60014 | surface_released | `{"reason":"exit","surface_id":11}` |
| 60016 | exit | `{"code":0,"protocol_error":null}` |

## g1-layer-probe (pid 783003)

- Log: `g1-layer-probe-1797796568432-783003.jsonl`
- Started: 1797796568432 ms, args ["--output","DP-1","--adapter","auto","--pace","callback","--duration","10"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 0, min 0, max 0 over 11 samples; 1 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--adapter","auto","--pace","callback","--duration","10"],"build_commit":"unknown","exe":"~/orca/workspaces/palette-wallpapers/weakfish/spikes/g1/target/release/g1-layer-probe","extra":{"ada...` |
| 0 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 0 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 0 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 0 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 0 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 36 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 53 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 10002 | duration_elapsed | `{"seconds":10}` |
| 10003 | surface_released | `{"reason":"exit","surface_id":11}` |
| 10005 | exit | `{"code":0,"protocol_error":null}` |

## g1-layer-probe (pid 783270)

- Log: `g1-layer-probe-1797796578441-783270.jsonl`
- Started: 1797796578441 ms, args ["--output","DP-1","--adapter","llvmpipe","--fps","30","--pace","timer","--duration","10"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `llvmpipe (LLVM 22.1.8, 256 bits)` (Cpu, Mesa 26.3.2 (LLVM 22.1.8)), preference Name("llvmpipe"), present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 28, min 28, max 29 over 11 samples; 281 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--adapter","llvmpipe","--fps","30","--pace","timer","--duration","10"],"build_commit":"unknown","exe":"~/orca/workspaces/palette-wallpapers/weakfish/spikes/g1/target/release/g1-layer-probe"...` |
| 1 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 1 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 1 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 1 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 1 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 36 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0x0000","device_type":"Cpu","driver":"llvmpipe","driver_info":"Mesa 26.3.2 (LLVM 22.1.8)","name":"llvmpipe (LLVM 22.1.8, 256 bits)","surface_supported":true,"vendor":"0x10005"}...` |
| 51 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 10015 | duration_elapsed | `{"seconds":10}` |
| 10019 | surface_released | `{"reason":"exit","surface_id":11}` |
| 10021 | exit | `{"code":0,"protocol_error":null}` |

## g1-layer-probe (pid 783527)

- Log: `g1-layer-probe-1797796588469-783527.jsonl`
- Started: 1797796588469 ms, args ["--output","DP-1","--fps","30","--pace","timer"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 29, min 29, max 30 over 5 samples; 118 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--fps","30","--pace","timer"],"build_commit":"unknown","exe":"~/orca/workspaces/palette-wallpapers/weakfish/spikes/g1/target/release/g1-layer-probe","extra":{"adapter":"Auto","duration_s":0...` |
| 0 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 0 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 1 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 1 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 1 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 33 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 50 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 4001 | signal | `{"signal":2}` |
| 4001 | surface_released | `{"reason":"exit","surface_id":11}` |
| 4003 | exit | `{"code":0,"protocol_error":null}` |

## g1-layer-probe (pid 783664)

- Log: `g1-layer-probe-1797796592477-783664.jsonl`
- Started: 1797796592477 ms, args ["--output","DP-1","--fps","30","--pace","timer"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 30, min 29, max 30 over 5 samples; 118 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--fps","30","--pace","timer"],"build_commit":"unknown","exe":"~/orca/workspaces/palette-wallpapers/weakfish/spikes/g1/target/release/g1-layer-probe","extra":{"adapter":"Auto","duration_s":0...` |
| 0 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 0 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 0 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 0 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 0 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 33 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 51 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 4001 | signal | `{"signal":15}` |
| 4001 | surface_released | `{"reason":"exit","surface_id":11}` |
| 4003 | exit | `{"code":0,"protocol_error":null}` |

## g1-layer-probe (pid 783810)

- Log: `g1-layer-probe-1797796596485-783810.jsonl`
- Started: 1797796596485 ms, args ["--output","DP-1","--fps","30","--pace","timer"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 30, min 29, max 31 over 39 samples; 1134 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--fps","30","--pace","timer"],"build_commit":"unknown","exe":"~/orca/workspaces/palette-wallpapers/weakfish/spikes/g1/target/release/g1-layer-probe","extra":{"adapter":"Auto","duration_s":0...` |
| 0 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 0 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 0 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 0 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 0 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 36 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 53 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 3043 | output_updated | `{"output":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 3043 | integer_scale | `{"factor":2,"output":"DP-1"}` |
| 3044 | configure | `{"count":2,"logical_height":1152,"logical_width":2752,"output":"DP-1","output_info":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"tr...` |
| 3055 | swapchain_configured | `{"logical_height":1152,"logical_width":2752,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1152,"buffer_width":2752,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 3056 | output_updated | `{"output":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 3056 | output_updated | `{"output":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 3062 | output_updated | `{"output":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 3068 | output_updated | `{"output":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 8085 | output_updated | `{"output":{"logical_size":[2293,960],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 8085 | configure | `{"count":3,"logical_height":960,"logical_width":2293,"output":"DP-1","output_info":{"logical_size":[2293,960],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"tran...` |
| 8102 | swapchain_configured | `{"logical_height":960,"logical_width":2293,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":960,"buffer_width":2293,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 8103 | output_updated | `{"output":{"logical_size":[2293,960],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 8103 | output_updated | `{"output":{"logical_size":[2293,960],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 8103 | output_updated | `{"output":{"logical_size":[2293,960],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 8103 | output_updated | `{"output":{"logical_size":[2293,960],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 13117 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 13117 | integer_scale | `{"factor":1,"output":"DP-1"}` |
| 13117 | configure | `{"count":4,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 13126 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 13126 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 13127 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 13133 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 13136 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 18144 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":143975,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 18147 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":143975,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 18152 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":143975,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 18155 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":143975,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 23161 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 23165 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 23169 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 23173 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 28198 | output_updated | `{"output":{"logical_size":[1440,3440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"_90"}}` |
| 28198 | configure | `{"count":5,"logical_height":3440,"logical_width":1440,"output":"DP-1","output_info":{"logical_size":[1440,3440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 28218 | swapchain_configured | `{"logical_height":3440,"logical_width":1440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":3440,"buffer_width":1440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 28219 | output_updated | `{"output":{"logical_size":[1440,3440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"_90"}}` |
| 28229 | output_updated | `{"output":{"logical_size":[1440,3440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"_90"}}` |
| 28239 | output_updated | `{"output":{"logical_size":[1440,3440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"_90"}}` |
| 33260 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 33260 | configure | `{"count":6,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 33262 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 33263 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 33269 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 33271 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 38325 | signal | `{"signal":2}` |
| 38325 | surface_released | `{"reason":"exit","surface_id":11}` |
| 38327 | exit | `{"code":0,"protocol_error":null}` |

## g1-agent-randr-check (pid None)

- Log: `g1-agent-randr-check-1797796715872-791060.jsonl`
- Exit: no exit record (still running, killed, crashed or log cut)
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | step | `{"detail":{"scale_before":"100%"},"step":"start"}` |
| 3024 | step | `{"detail":{"code":0},"step":"test-only-returned"}` |
| 8028 | step | `{"detail":{"scale_now":"125%"},"step":"test-only-after-5s"}` |
| 11052 | step | `{"detail":{"scale_now":"100%"},"step":"restored-1"}` |
| 11075 | step | `{"detail":{"code":0,"scale_now":"125%"},"step":"apply-scale-1.25"}` |
| 16103 | step | `{"detail":{"code":0,"scale_now":"150%"},"step":"apply-scale-1.5"}` |
| 21127 | step | `{"detail":{"code":0,"scale_now":"100%"},"step":"apply-scale-1"}` |
| 26213 | step | `{"detail":{"code":0},"step":"probe-exit"}` |
| 26223 | step | `{"detail":{"scale_now":"100%"},"step":"end"}` |

## g1-layer-probe (pid 791071)

- Log: `g1-layer-probe-1797796715877-791071.jsonl`
- Started: 1797796715877 ms, args ["--output","DP-1","--fps","30","--pace","timer"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 30, min 29, max 31 over 27 samples; 777 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--fps","30","--pace","timer"],"build_commit":"unknown","exe":"~/orca/workspaces/palette-wallpapers/weakfish/spikes/g1/target/release/g1-layer-probe","extra":{"adapter":"Auto","duration_s":0...` |
| 0 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 0 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 0 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 0 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 0 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 34 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 52 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 3013 | output_updated | `{"output":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 3013 | integer_scale | `{"factor":2,"output":"DP-1"}` |
| 3013 | configure | `{"count":2,"logical_height":1152,"logical_width":2752,"output":"DP-1","output_info":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"tr...` |
| 3024 | swapchain_configured | `{"logical_height":1152,"logical_width":2752,"output":"DP-1","scale":1.25,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 3024 | output_updated | `{"output":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 3024 | output_updated | `{"output":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 8039 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 8039 | integer_scale | `{"factor":1,"output":"DP-1"}` |
| 8039 | configure | `{"count":3,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 8048 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 8048 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 8048 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 11063 | output_updated | `{"output":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 11063 | integer_scale | `{"factor":2,"output":"DP-1"}` |
| 11063 | configure | `{"count":4,"logical_height":1152,"logical_width":2752,"output":"DP-1","output_info":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"tr...` |
| 11072 | swapchain_configured | `{"logical_height":1152,"logical_width":2752,"output":"DP-1","scale":1.25,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 11072 | output_updated | `{"output":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 11072 | output_updated | `{"output":{"logical_size":[2752,1152],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 16089 | output_updated | `{"output":{"logical_size":[2293,960],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 16089 | configure | `{"count":5,"logical_height":960,"logical_width":2293,"output":"DP-1","output_info":{"logical_size":[2293,960],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"tran...` |
| 16099 | swapchain_configured | `{"logical_height":960,"logical_width":2293,"output":"DP-1","scale":1.5,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 16099 | output_updated | `{"output":{"logical_size":[2293,960],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 16099 | output_updated | `{"output":{"logical_size":[2293,960],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":2,"transform":"Normal"}}` |
| 21115 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 21116 | integer_scale | `{"factor":1,"output":"DP-1"}` |
| 21116 | configure | `{"count":6,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 21124 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 21124 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 21124 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 26205 | signal | `{"signal":2}` |
| 26206 | surface_released | `{"reason":"exit","surface_id":11}` |
| 26208 | exit | `{"code":0,"protocol_error":null}` |

## cosmic-bg-candidate1 (pid 823841)

- Log: `cosmic-bg-candidate1-1797797179680-823841.jsonl`
- Started: 1797797179680 ms, args [], kernel `7.3.8-200.fc44.x86_64`, build `15fe81a-dirty`
- Exit: no exit record (still running, killed, crashed or log cut)
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on X11-0: median 30.0, min 29, max 30 over 12 samples; 357 frames in total
- Error-like events: 1

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":[],"build_commit":"15fe81a-dirty","exe":"~/orca/workspaces/palette-wallpapers/weakfish/spikes/g1/target/candidates/cosmic-bg-candidate1","extra":{"base":"cosmic-bg 1.12.0 (54c39c4f)","candidate":1,"path_env":"...` |
| 1 | layer_created | `{"layer":"Background","namespace":"wallpaper","output":{"logical_size":[1280,800],"mode":{"h":800,"refresh_mhz":60000,"w":1280},"name":"X11-0","scale_factor":1,"transform":"Normal"},"seat_bound":false,"show_on_lock":t...` |
| 1 | configure | `{"logical":[1280,800],"output":{"logical_size":[1280,800],"mode":{"h":800,"refresh_mhz":60000,"w":1280},"name":"X11-0","scale_factor":1,"transform":"Normal"},"surface_id":15}` |
| 4001 | managed_changed | `{"from":"None","to":"All"}` |
| 4001 | show_on_lock | `{"show":false,"surface_id":15}` |
| 4034 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 4056 | swapchain_configured | `{"logical":[1280,800],"output":"X11-0","scale":1.0,"swapchain":{"buffer_height":800,"buffer_width":1280,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 9057 | inject_read | `{"parsed":"DeviceLost","raw":"device-lost"}` |
| 9057 | fallback_native | `{"reason":"injected device loss","retry_available":true}` |
| 9057 | show_on_lock | `{"show":true,"surface_id":15}` |
| 14060 | gpu_retry | `{}` |
| 14060 | show_on_lock | `{"show":false,"surface_id":15}` |
| 14088 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 14104 | swapchain_configured | `{"logical":[1280,800],"output":"X11-0","scale":1.0,"swapchain":{"buffer_height":800,"buffer_width":1280,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 18105 | managed_changed | `{"from":"All","to":"None"}` |
| 18105 | show_on_lock | `{"show":true,"surface_id":15}` |
| 21105 | managed_changed | `{"from":"None","to":"All"}` |
| 21105 | show_on_lock | `{"show":false,"surface_id":15}` |
| 21108 | swapchain_configured | `{"logical":[1280,800],"output":"X11-0","scale":1.0,"swapchain":{"buffer_height":800,"buffer_width":1280,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 24108 | inject_read | `{"parsed":"Exit0","raw":"exit0"}` |
| 24108 | fatal | `{"cause":"injected unrecoverable error (exit0)","exit_code":1}` |

## cosmic-bg-candidate1 (pid 824272)

- Log: `cosmic-bg-candidate1-1797797203885-824272.jsonl`
- Started: 1797797203885 ms, args [], kernel `7.3.8-200.fc44.x86_64`, build `15fe81a-dirty`
- Exit: no exit record (still running, killed, crashed or log cut)
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on X11-0: median 30, min 30, max 30 over 3 samples; 90 frames in total
- Error-like events: 1

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":[],"build_commit":"15fe81a-dirty","exe":"~/orca/workspaces/palette-wallpapers/weakfish/spikes/g1/target/candidates/cosmic-bg-candidate1","extra":{"base":"cosmic-bg 1.12.0 (54c39c4f)","candidate":1,"path_env":"...` |
| 1 | layer_created | `{"layer":"Background","namespace":"wallpaper","output":{"logical_size":[1280,800],"mode":{"h":800,"refresh_mhz":60000,"w":1280},"name":"X11-0","scale_factor":1,"transform":"Normal"},"seat_bound":false,"show_on_lock":t...` |
| 1 | configure | `{"logical":[1280,800],"output":{"logical_size":[1280,800],"mode":{"h":800,"refresh_mhz":60000,"w":1280},"name":"X11-0","scale_factor":1,"transform":"Normal"},"surface_id":15}` |
| 1001 | managed_changed | `{"from":"None","to":"All"}` |
| 1001 | show_on_lock | `{"show":false,"surface_id":15}` |
| 1035 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 1052 | swapchain_configured | `{"logical":[1280,800],"output":"X11-0","scale":1.0,"swapchain":{"buffer_height":800,"buffer_width":1280,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 4052 | inject_read | `{"parsed":"Panic","raw":"panic"}` |
| 4052 | fatal | `{"cause":"injected panic"}` |

## cosmic-bg-candidate2 (pid 825812)

- Log: `cosmic-bg-candidate2-1797797244712-825812.jsonl`
- Started: 1797797244712 ms, args [], kernel `7.3.8-200.fc44.x86_64`, build `15fe81a-dirty`
- Exit: no exit record (still running, killed, crashed or log cut)
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on X11-0: median 30, min 29, max 30 over 11 samples; 327 frames in total
- Error-like events: 1

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":[],"build_commit":"15fe81a-dirty","exe":"~/orca/workspaces/palette-wallpapers/weakfish/spikes/g1/target/candidates/cosmic-bg-candidate2","extra":{"base":"cosmic-bg 1.12.0 (54c39c4f)","candidate":2,"path_env":"...` |
| 0 | layer_created | `{"layer":"Background","namespace":"wallpaper","output":{"logical_size":[1280,800],"mode":{"h":800,"refresh_mhz":60000,"w":1280},"name":"X11-0","scale_factor":1,"transform":"Normal"},"seat_bound":false,"show_on_lock":t...` |
| 1 | configure | `{"logical":[1280,800],"output":{"logical_size":[1280,800],"mode":{"h":800,"refresh_mhz":60000,"w":1280},"name":"X11-0","scale_factor":1,"transform":"Normal"},"surface_id":15}` |
| 5001 | managed_changed | `{"from":"None","to":"All"}` |
| 5001 | show_on_lock | `{"show":false,"surface_id":15}` |
| 5037 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 5055 | swapchain_configured | `{"logical":[1280,800],"output":"X11-0","scale":1.0,"swapchain":{"buffer_height":800,"buffer_width":1280,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 9056 | inject_read | `{"parsed":"DeviceLost","raw":"device-lost"}` |
| 9056 | fallback_native | `{"reason":"injected device loss","retry_available":true}` |
| 9056 | show_on_lock | `{"show":true,"surface_id":15}` |
| 14059 | gpu_retry | `{}` |
| 14059 | show_on_lock | `{"show":false,"surface_id":15}` |
| 14089 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 14105 | swapchain_configured | `{"logical":[1280,800],"output":"X11-0","scale":1.0,"swapchain":{"buffer_height":800,"buffer_width":1280,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 18105 | managed_changed | `{"from":"All","to":"None"}` |
| 18105 | show_on_lock | `{"show":true,"surface_id":15}` |
| 21106 | managed_changed | `{"from":"None","to":"All"}` |
| 21106 | show_on_lock | `{"show":false,"surface_id":15}` |
| 21108 | swapchain_configured | `{"logical":[1280,800],"output":"X11-0","scale":1.0,"swapchain":{"buffer_height":800,"buffer_width":1280,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 24109 | inject_read | `{"parsed":"Exit0","raw":"exit0"}` |
| 24109 | fatal | `{"cause":"injected unrecoverable error (exit0)","exit_code":1}` |

## cosmic-bg-candidate2 (pid 826484)

- Log: `cosmic-bg-candidate2-1797797268926-826484.jsonl`
- Started: 1797797268926 ms, args [], kernel `7.3.8-200.fc44.x86_64`, build `15fe81a-dirty`
- Exit: no exit record (still running, killed, crashed or log cut)
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on X11-0: median 30, min 30, max 30 over 3 samples; 90 frames in total
- Error-like events: 1

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":[],"build_commit":"15fe81a-dirty","exe":"~/orca/workspaces/palette-wallpapers/weakfish/spikes/g1/target/candidates/cosmic-bg-candidate2","extra":{"base":"cosmic-bg 1.12.0 (54c39c4f)","candidate":2,"path_env":"...` |
| 1 | layer_created | `{"layer":"Background","namespace":"wallpaper","output":{"logical_size":[1280,800],"mode":{"h":800,"refresh_mhz":60000,"w":1280},"name":"X11-0","scale_factor":1,"transform":"Normal"},"seat_bound":false,"show_on_lock":t...` |
| 1 | configure | `{"logical":[1280,800],"output":{"logical_size":[1280,800],"mode":{"h":800,"refresh_mhz":60000,"w":1280},"name":"X11-0","scale_factor":1,"transform":"Normal"},"surface_id":15}` |
| 1001 | managed_changed | `{"from":"None","to":"All"}` |
| 1001 | show_on_lock | `{"show":false,"surface_id":15}` |
| 1037 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 1053 | swapchain_configured | `{"logical":[1280,800],"output":"X11-0","scale":1.0,"swapchain":{"buffer_height":800,"buffer_width":1280,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 4054 | inject_read | `{"parsed":"Panic","raw":"panic"}` |
| 4054 | fatal | `{"cause":"injected panic"}` |


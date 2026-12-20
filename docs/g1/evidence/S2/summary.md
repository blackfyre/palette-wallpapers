# G1 evidence summary

- Records: 327 from 10 files. Malformed lines skipped: 0.
- Time span (unix ms): 1797798646858 to 1797798991381.

## g1-s2 (pid None)

- Log: `g1-s2-1797798646858-898706.jsonl`
- Exit: no exit record (still running, killed, crashed or log cut)
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | step | `{"detail":null,"step":"visual-start"}` |
| 45020 | step | `{"detail":{"code":0},"step":"visual-end"}` |

## g1-layer-probe (pid 898712)

- Log: `g1-layer-probe-1797798646859-898712.jsonl`
- Started: 1797798646860 ms, args ["--output","DP-1","--pace","callback","--duration","45"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 60.0, min 56, max 61 over 46 samples; 2687 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--pace","callback","--duration","45"],"build_commit":"unknown","exe":"~/Projects/blackfyre/palette-wallpapers/spikes/g1/target/release/g1-layer-probe","extra":{"adapter":"Auto","duration_s"...` |
| 0 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 0 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 0 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 0 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 0 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 34 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 45 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 45013 | duration_elapsed | `{"seconds":45}` |
| 45014 | surface_released | `{"reason":"exit","surface_id":11}` |
| 45015 | exit | `{"code":0,"protocol_error":null}` |

## g1-s2 (pid None)

- Log: `g1-s2-1797798738059-907661.jsonl`
- Exit: no exit record (still running, killed, crashed or log cut)
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | step | `{"detail":null,"step":"visual-start"}` |
| 45021 | step | `{"detail":{"code":0},"step":"visual-end"}` |

## g1-layer-probe (pid 907667)

- Log: `g1-layer-probe-1797798738061-907667.jsonl`
- Started: 1797798738061 ms, args ["--output","DP-1","--pace","callback","--duration","45"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 60.0, min 52, max 60 over 46 samples; 2683 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--pace","callback","--duration","45"],"build_commit":"unknown","exe":"~/Projects/blackfyre/palette-wallpapers/spikes/g1/target/release/g1-layer-probe","extra":{"adapter":"Auto","duration_s"...` |
| 0 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 0 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 0 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 0 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 0 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 35 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 46 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 45014 | duration_elapsed | `{"seconds":45}` |
| 45014 | surface_released | `{"reason":"exit","surface_id":11}` |
| 45016 | exit | `{"code":0,"protocol_error":null}` |

## g1-s2 (pid None)

- Log: `g1-s2-1797798792572-909331.jsonl`
- Exit: no exit record (still running, killed, crashed or log cut)
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | step | `{"detail":null,"step":"refresh-start"}` |
| 15011 | step | `{"detail":null,"step":"refresh-143.975"}` |
| 30020 | step | `{"detail":null,"step":"refresh-59.973"}` |
| 50016 | step | `{"detail":{"code":0},"step":"refresh-end"}` |
| 50024 | step | `{"detail":null,"step":"restore"}` |

## g1-layer-probe (pid 909337)

- Log: `g1-layer-probe-1797798792575-909337.jsonl`
- Started: 1797798792575 ms, args ["--output","DP-1","--pace","callback","--duration","50"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 60, min 48, max 144 over 51 samples; 4210 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--pace","callback","--duration","50"],"build_commit":"unknown","exe":"~/Projects/blackfyre/palette-wallpapers/spikes/g1/target/release/g1-layer-probe","extra":{"adapter":"Auto","duration_s"...` |
| 0 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 0 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 0 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 0 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 0 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 37 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 47 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 15005 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":143975,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 15008 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":143975,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 30014 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 30017 | output_updated | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 50009 | duration_elapsed | `{"seconds":50}` |
| 50009 | surface_released | `{"reason":"exit","surface_id":11}` |
| 50011 | exit | `{"code":0,"protocol_error":null}` |

## g1-s2 (pid None)

- Log: `g1-s2-1797798862015-911172.jsonl`
- Exit: no exit record (still running, killed, crashed or log cut)
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | step | `{"detail":null,"step":"replug-start"}` |
| 85214 | step | `{"detail":{"code":0},"step":"replug-end"}` |

## g1-layer-probe (pid 911178)

- Log: `g1-layer-probe-1797798862017-911178.jsonl`
- Started: 1797798862017 ms, args ["--output","DP-1","--fps","30","--pace","timer","--duration","120"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 30.0, min 7, max 30 over 76 samples; 2234 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--fps","30","--pace","timer","--duration","120"],"build_commit":"unknown","exe":"~/Projects/blackfyre/palette-wallpapers/spikes/g1/target/release/g1-layer-probe","extra":{"adapter":"Auto","...` |
| 1 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 1 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 1 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 1 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 1 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 55 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 64 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 58975 | output_removed | `{"output":"DP-1"}` |
| 58976 | surface_released | `{"reason":"output_removed","surface_id":11}` |
| 68076 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 68076 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 68077 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 68077 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 68081 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 85208 | signal | `{"signal":2}` |
| 85209 | surface_released | `{"reason":"exit","surface_id":11}` |
| 85210 | exit | `{"code":0,"protocol_error":null}` |

## g1-s2 (pid None)

- Log: `g1-s2-1797798968172-913799.jsonl`
- Exit: no exit record (still running, killed, crashed or log cut)
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | step | `{"detail":null,"step":"lock-start"}` |
| 5002 | step | `{"detail":null,"step":"lock-session"}` |

## g1-layer-probe (pid 913813)

- Log: `g1-layer-probe-1797798968174-913813.jsonl`
- Started: 1797798968174 ms, args ["--output","DP-1","--fps","30","--pace","timer","--duration","120"], kernel `7.3.8-200.fc44.x86_64`, build `unknown`
- Exit: {"code":0,"protocol_error":null}
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 30.0, min 29, max 30 over 24 samples; 690 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":["--output","DP-1","--fps","30","--pace","timer","--duration","120"],"build_commit":"unknown","exe":"~/Projects/blackfyre/palette-wallpapers/spikes/g1/target/release/g1-layer-probe","extra":{"adapter":"Auto","...` |
| 1 | globals | `{"advertised_count":60,"bound":["wl_compositor","zwlr_layer_shell_v1","wp_viewporter","wp_fractional_scale_manager_v1 (if advertised)","wl_output","zxdg_output_manager_v1"],"fractional_scale":true,"seat_bound":false,"...` |
| 1 | output_added | `{"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"transform":"Normal"}}` |
| 1 | surface_created | `{"exclusive_zone":-1,"input_region":"empty","keyboard_interactivity":"None","layer":"Bottom","namespace":"g1-layer-probe","output":"DP-1","surface_id":11}` |
| 1 | preferred_scale | `{"output":"DP-1","scale":1.0,"scale_120":120}` |
| 1 | configure | `{"count":1,"logical_height":1440,"logical_width":3440,"output":"DP-1","output_info":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"model":"DELL S3422DWG","name":"DP-1","scale_factor":1,"tr...` |
| 36 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 48 | swapchain_configured | `{"logical_height":1440,"logical_width":3440,"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 23205 | signal | `{"signal":2}` |
| 23205 | surface_released | `{"reason":"exit","surface_id":11}` |
| 23207 | exit | `{"code":0,"protocol_error":null}` |


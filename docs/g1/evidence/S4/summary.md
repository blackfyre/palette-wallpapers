# G1 evidence summary

- Records: 359 from 1 files. Malformed lines skipped: 0.
- Time span (unix ms): 1797834814431 to 1797835309830.

## cosmic-bg-candidate2 (pid 234223)

- Log: `cosmic-bg-candidate2-1797834814431-234223.jsonl`
- Started: 1797834814431 ms, args [], kernel `7.3.9-200.fc44.x86_64`, build `2af9f78`
- Exit: no exit record (still running, killed, crashed or log cut)
- Adapter: `Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)` (DiscreteGpu, Mesa 26.3.2), preference Auto, present modes ['Mailbox', 'Fifo'], formats ['Bgra8UnormSrgb', 'Rgba8UnormSrgb', 'Rgba16Float', 'Rgb10a2Unorm', 'Bgra8Unorm', 'Rgba8Unorm']
- Frames per second on DP-1: median 30, min 13, max 30 over 323 samples; 9537 frames in total
- Error-like events: 0

| ms since start | event | data |
|---|---|---|
| 0 | start | `{"args":[],"build_commit":"2af9f78","exe":"~/.local/bin/cosmic-bg","extra":{"base":"cosmic-bg 1.12.0 (54c39c4f)","candidate":2,"path_local_bin_first":true,"surface_strategy":"cosmic-bg layer surface itself"},"kernel":...` |
| 6 | layer_created | `{"layer":"Background","namespace":"wallpaper","output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"name":"DP-1","scale_factor":1,"transform":"Normal"},"seat_bound":false,"show_on_lock":...` |
| 11 | configure | `{"logical":[3440,1440],"output":{"logical_size":[3440,1440],"mode":{"h":1440,"refresh_mhz":59973,"w":3440},"name":"DP-1","scale_factor":1,"transform":"Normal"},"surface_id":15}` |
| 1006 | managed_changed | `{"from":"None","to":"Names([\"DP-1\"])"}` |
| 1007 | show_on_lock | `{"show":false,"surface_id":15}` |
| 1051 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 1064 | swapchain_configured | `{"logical":[3440,1440],"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 28066 | managed_changed | `{"from":"Names([\"DP-1\"])","to":"None"}` |
| 28067 | show_on_lock | `{"show":true,"surface_id":15}` |
| 37111 | managed_changed | `{"from":"None","to":"Names([\"DP-1\"])"}` |
| 37112 | show_on_lock | `{"show":false,"surface_id":15}` |
| 37114 | swapchain_configured | `{"logical":[3440,1440],"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 112120 | managed_changed | `{"from":"Names([\"DP-1\"])","to":"None"}` |
| 112120 | show_on_lock | `{"show":true,"surface_id":15}` |
| 129191 | managed_changed | `{"from":"None","to":"Names([\"DP-1\"])"}` |
| 129191 | show_on_lock | `{"show":false,"surface_id":15}` |
| 129193 | swapchain_configured | `{"logical":[3440,1440],"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 478212 | inject_read | `{"parsed":"DeviceLost","raw":"device-lost"}` |
| 478212 | fallback_native | `{"reason":"injected device loss","retry_available":true}` |
| 478212 | show_on_lock | `{"show":true,"surface_id":15}` |
| 483284 | gpu_retry | `{}` |
| 483284 | show_on_lock | `{"show":false,"surface_id":15}` |
| 483311 | gpu_adapter_selected | `{"adapter":{"backend":"Vulkan","device":"0xe212","device_type":"DiscreteGpu","driver":"Intel open-source Mesa driver","driver_info":"Mesa 26.3.2","name":"Intel(R) Arc(tm) Pro B50 Graphics (BMG G21)","surface_supported...` |
| 483327 | swapchain_configured | `{"logical":[3440,1440],"output":"DP-1","scale":1.0,"swapchain":{"buffer_height":1440,"buffer_width":3440,"format":"Bgra8Unorm","host_mode":"Opaque","present_mode":"Mailbox"}}` |
| 495328 | managed_changed | `{"from":"Names([\"DP-1\"])","to":"None"}` |
| 495329 | show_on_lock | `{"show":true,"surface_id":15}` |


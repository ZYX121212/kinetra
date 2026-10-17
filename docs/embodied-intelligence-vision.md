# Kinetra 具身智能愿景与实施目标

更新日期：2026-10-05。

本文件保留原始 RobotOS 愿景，并追加自主具身智能的目标、缺失能力和验收标准，作为后续 goal 的依据。RobotOS 是原稿的概念名称，当前项目名称为 Kinetra。

阅读顺序：原始愿景说明方向；文末“28. 自主具身智能愿景与实施目标”定义本次补充目标。原稿中的示例 API、crate 列表、服务划分、性能和生态判断均为历史构想，不表示当前已实现能力，也不构成架构变更许可。若原稿与当前工程契约不一致，以 [AGENTS.md](../AGENTS.md)、[架构说明](architecture.md) 和下文明确的执行边界为准。

本次为文档更新，不新增 crate、依赖、协议或硬件动作，不宣称已完成真实机器人接入。

---

> **不要做“Rust 版 ROS”。**
> 要做的是：**面向具身智能时代、以 AI/Policy/Skill/State/Safety 为一等公民的 RobotOS。**

这两者差别非常大。

我甚至认为，如果设计得好，它可以成为你现在最值得长期投入的开源项目之一。

---

# 1. 我会怎么定义这个项目

一句话：

> **一个用 Rust 构建的、AI-native、production-grade 的机器人运行时。**

更完整一点：

> **RobotOS = 面向 Physical AI 的机器人执行、通信、模型、技能、安全、设备与生命周期运行时。**

它不负责替代 Linux。

而是：

```text
┌──────────────────────────────────────────────┐
│                  Applications                │
│     Humanoid / Arm / Mobile / Drone / ...    │
├──────────────────────────────────────────────┤
│                Agent Runtime                 │
│          LLM / VLM / VLA / Planner           │
├──────────────────────────────────────────────┤
│                 Skill Runtime                │
│    grasp / walk / navigate / inspect / ...   │
├──────────────────────────────────────────────┤
│                 Model Runtime                │
│ ONNX / TensorRT / RKNN / Candle / Custom     │
├──────────────────────────────────────────────┤
│                State / World                 │
│ robot state / scene / memory / capabilities  │
├──────────────────────────────────────────────┤
│                 Safety Kernel                │
│ limit / watchdog / fallback / arbitration    │
├──────────────────────────────────────────────┤
│                 Robot Runtime                │
│ lifecycle / IPC / scheduler / resources      │
├──────────────────────────────────────────────┤
│                    HAL                       │
│ motor / camera / lidar / imu / force / audio │
├──────────────────────────────────────────────┤
│            Linux / RT Linux / RTOS           │
└──────────────────────────────────────────────┘
```

**这里中间这一大坨，才是你应该写的 RobotOS。**

而不是：

```text
Bootloader
Kernel
Filesystem
Network stack
```

这些东西自己重写没有意义。

---

# 2. 真正的核心创新，不应该是 Rust

这一点特别重要。

**Rust 是实现手段，不是产品定义。**

如果你的项目 README 写成：

> A robotics framework written in Rust.

我觉得吸引力一般。

如果写成：

> An AI-native runtime for physical intelligence.

就完全不一样。

为什么？

因为 ROS 的抽象本质上还是：

```text
Node
Topic
Message
Service
Action
```

这是非常典型的机器人软件时代抽象。

但具身智能时代真正应该成为一级抽象的是：

```text
Device

State

Model

Policy

Skill

Intent

Capability

Resource

Safety

Episode
```

我认为这是你这个项目最核心的思想。

---

# 3. ROS 是 Message-centric

传统 ROS 世界：

```text
camera
   ↓
/camera/image
   ↓
perception_node
   ↓
/objects
   ↓
planning_node
   ↓
/trajectory
   ↓
controller
```

它关注的是：

> **数据怎么从 Node A 到 Node B。**

而 AI-native RobotOS 应该关注：

> **机器人现在知道什么、能做什么、想做什么、允许做什么。**

变成：

```text
Observation
     ↓
World State
     ↓
Model / Agent
     ↓
Intent
     ↓
Skill
     ↓
Safety Arbitration
     ↓
Policy / Controller
     ↓
Actuator
```

这才是 AI-native。

---

# 4. 我认为你应该定义 9 个核心 Primitive

如果是我设计，我会直接把 RobotOS 的哲学固定在这些对象上。

## ① Device

物理设备。

```rust
trait Device {
    fn id(&self) -> DeviceId;
    fn health(&self) -> Health;
}
```

然后：

```text
Camera
IMU
Motor
LiDAR
ForceSensor
Microphone
Speaker
Battery
```

都只是 Device。

---

# 5. 第二个：State

我认为 **State Store 会成为整个系统最重要的组件之一**。

不是所有东西都应该变成：

```text
topic → subscribe → cache
```

机器人应该有统一状态：

```text
RobotState
├── joints
├── base
├── battery
├── temperature
├── imu
├── contacts
├── localization
└── mode

WorldState
├── humans
├── objects
├── obstacles
├── semantic_map
├── scene
└── task_context
```

于是：

```rust
let robot = ctx.state().robot();
let world = ctx.state().world();

if robot.battery < 0.15 {
    ...
}
```

这比让 AI Agent 自己订阅 20 个 topic 合理得多。

---

# 6. 第三个：Model

**Model 应该是一等公民。**

这个特别重要。

传统机器人框架里的 AI 模型通常只是某个 Node 内部的实现细节。

AI-native RobotOS 应该直接认识：

```text
model://sam
model://yolo
model://depth
model://vla
model://locomotion
model://grasp
```

例如：

```rust
let model = runtime
    .models()
    .load("locomotion-v3")
    .await?;
```

RobotOS 知道：

```text
模型版本
模型 backend
输入输出
GPU/NPU占用
内存
latency
deadline
health
fallback
```

甚至：

```text
locomotion-v3
      ↓ crash

locomotion-v2
      ↓
fallback
```

这已经开始有“OS”的味道了。

---

# 7. 第四个：Policy

Policy 和 Model 不完全一样。

比如：

```text
LocomotionPolicy
ManipulationPolicy
NavigationPolicy
GraspPolicy
RecoveryPolicy
```

它应该有：

```text
Input State
Output Action
Hz
Deadline
Resource requirement
Safety constraints
Fallback
```

比如：

```text
locomotion

frequency: 50Hz
deadline: 10ms

input:
    imu
    joints
    command

output:
    joint_target

fallback:
    safe_stand
```

这其实已经非常接近机器人时代的：

> **process + scheduling contract**

---

# 8. 第五个：Skill

这是 AI-native RobotOS 最重要的 API 之一。

LLM/VLA 不应该直接碰：

```text
motor.set_torque()
```

而应该调用：

```text
walk_to()
pick()
place()
look_at()
follow()
sit()
stand()
open_door()
dock()
```

例如：

```rust
#[skill]
async fn pick(
    ctx: SkillContext,
    object: ObjectId,
) -> Result<PickResult> {
    ...
}
```

系统自动把它注册成：

```text
Skill
name: pick

input:
    object

requirements:
    arm
    camera

effects:
    object.in_gripper = true
```

Agent 能查询：

```text
robot.capabilities()
```

返回：

```text
walk
grasp
look
speak
navigate
dock
```

这才是真正适配 Agent 的 RobotOS。

---

# 9. 第六个：Intent

这是我非常建议你重点设计的概念。

**AI 永远发送 Intent，而不是直接发送 actuator command。**

例如 Agent：

```text
walk velocity=1.0
```

不是直接：

```text
motor 1 = xxx
motor 2 = xxx
```

而是：

```text
Agent
 ↓
Intent {
    motion: Forward,
    velocity: 1.0
}
 ↓
Safety
 ↓
Arbitration
 ↓
Policy
 ↓
Controller
```

Microduck 其实已经采用了类似原则：外部 client 发送 intent，而 motor bus 和最终安全执行权归 `robotd`；其架构还明确规定控制 loop 不可以被其他 service 阻塞。

我认为这个思想应该直接成为你 RobotOS 的核心原则：

> **Agents propose. RobotOS disposes.**

或者中文：

> **AI 提议，RobotOS 决定是否执行。**

---

# 10. 第七个：Safety

Safety 不能是：

```text
if(...)
```

散落在代码里面。

应该是一个真正的系统组件：

```text
               AI
                │
              Intent
                ↓
       ┌─────────────────┐
       │  Safety Kernel  │
       └─────────────────┘
        ↓       ↓       ↓
     allow    clamp    reject
        │
        ↓
      Policy
```

例如：

```text
joint_limit
velocity_limit
torque_limit
thermal_limit
collision
fall_detection
workspace
human_distance
battery
watchdog
deadline
```

如果：

```text
Agent crash
Model timeout
Network lost
Camera crash
VLA hallucination
```

机器人仍然必须：

```text
safe
```

这是 Rust RobotOS 非常好的卖点。

---

# 11. 第八个：Resource

未来机器人会越来越像一台边缘 AI 数据中心。

可能有：

```text
CPU
GPU
NPU
RAM
VRAM
Camera
Motor bus
CAN
EtherCAT
Serial
```

多个模型争夺：

```text
GPU
```

所以你最终一定会遇到：

```text
VLA: 8GB VRAM
YOLO: 2GB
Depth: 3GB
Speech: 1GB
Navigation: 2GB
```

这时候 RobotOS 需要知道：

```text
Model A priority = high
Model B can unload
Model C deadline = 30ms
```

未来甚至可以做：

```text
Model Scheduler
```

这是一个非常有潜力的方向。

---

# 12. 第九个：Episode

这个我认为现有机器人系统普遍做得不够 AI-native。

AI 机器人最重要的数据资产之一：

> **Episode**

一次任务应该天然被记录为：

```text
Episode
├── sensor stream
├── robot state
├── world state
├── model input
├── model output
├── agent reasoning result
├── intents
├── skills
├── actions
├── safety intervention
├── errors
└── outcome
```

然后：

```text
record
 ↓
replay
 ↓
debug
 ↓
training
 ↓
evaluation
```

形成：

```text
Robot
 ↓
Experience
 ↓
Dataset
 ↓
Training
 ↓
New Policy
 ↓
Robot
```

这才是真正 AI-native 的闭环。

---

# 13. 因此整个 RobotOS 可以长成这样

我比较推荐：

```text
                        Agent
                  LLM / VLM / VLA
                         │
                         ▼
                ┌────────────────┐
                │ Agent Runtime  │
                └───────┬────────┘
                        │ Intent
                        ▼
                ┌────────────────┐
                │ Skill Runtime  │
                └───────┬────────┘
                        │
                        ▼
┌────────────┐    ┌───────────────┐
│World State │───▶│ Safety Kernel │
└────────────┘    └───────┬───────┘
                           │
                           ▼
                   ┌───────────────┐
                   │ Policy Runtime│
                   └───────┬───────┘
                           │
                   ┌───────▼───────┐
                   │Control Runtime│
                   └───────┬───────┘
                           │
                      Actuator
```

旁边还有：

```text
Model Runtime
Resource Manager
Recorder
Replay
Observability
Config
OTA
Lifecycle
```

---

# 14. Rust 应该负责什么？

我建议核心全部 Rust：

```text
robotos-core
robotos-runtime
robotos-hal
robotos-ipc
robotos-state
robotos-model
robotos-policy
robotos-skill
robotos-safety
robotos-record
robotos-config
robotos-supervisor
```

但一定不要陷入：

> AI-native RobotOS = everything must be Rust

这是错误路线。

必须允许：

```text
Python
C++
CUDA
TensorRT
ONNX Runtime
PyTorch
JAX
ROS2
```

接入。

最终最好：

```text
                RobotOS Core
                    Rust
            ┌─────────┼──────────┐
            ↓         ↓          ↓
          Rust      Python      C++
           SDK        SDK        SDK
```

---

# 15. 实时层和 async 层一定要分开

这是架构上最重要的规则之一。

千万不要写：

```rust
#[tokio::main]
async fn control_loop() {
    ...
}
```

然后所有机器人控制全 Tokio。

我建议：

```text
NON REALTIME
────────────────────────
Agent
network
cloud
OTA
config
telemetry
UI
LLM
                Tokio OK


SOFT REALTIME
────────────────────────
perception
policy
model inference


REALTIME ISLAND
────────────────────────
motor loop
joint controller
safety
watchdog
```

实时岛应该：

```text
Dedicated thread
CPU affinity
Preallocated memory
Bounded channel
No blocking IO
No network RPC
No unbounded allocation
No LLM
```

典型路径：

```text
Agent
 ↓
async runtime
 ↓
latest intent
 ↓
lock-free / bounded buffer
 ↓
RT controller
 ↓
motor
```

这一点 Microduck 的设计也很值得借鉴：它把 50 Hz control loop 和 motor bus 的所有权集中到 `robotd`，并明确要求控制循环不能同步等待其他服务。

---

# 16. IPC 我建议不要自己从零发明

可以拆成两个 plane。

## Control Plane

小消息：

```text
start
stop
configure
load model
call skill
health
lifecycle
```

可以：

```text
Unix Socket
RPC
```

## Data Plane

大数据：

```text
Camera
LiDAR
Point Cloud
Tensor
Feature
Audio
```

走：

```text
Shared Memory
Zero-copy
Ring Buffer
```

跨机器：

```text
Zenoh
```

我目前会很认真考虑 Zenoh 作为远端/分布式 transport，因为 ROS 2 已经有官方 `rmw_zenoh`，Zenoh 自身也支持 shared-memory 优化。

但：

> **RobotOS API 不应该等于 Zenoh API。**

最好：

```text
RobotOS Bus
     │
 ┌───┼─────────┐
 ↓   ↓         ↓
SHM Zenoh  ROS2 bridge
```

以后底层随便换。

---

# 17. ROS2 不应该是敌人

这是一个非常重要的战略选择。

不要宣传：

> Kill ROS.

反而应该：

```text
               RobotOS
                  │
          ┌───────┴────────┐
          │                │
     Native Rust        ROS Bridge
          │                │
       RobotOS            ROS2
```

因为 ROS 的设备和算法生态太巨大了。

而且 Open Robotics 自己在 2026 战略中明确把 **Physical AI 支持**与 **Rust / production-grade tooling**都列为了重点方向。

这意味着你的最佳位置可能不是：

> another ROS

而是：

> **Physical AI Runtime that can coexist with ROS.**

---

# 18. 项目结构我甚至建议直接这么设计

```text
robotos/
│
├── crates/
│   │
│   ├── core/
│   │   ├── ids
│   │   ├── time
│   │   ├── error
│   │   └── types
│   │
│   ├── runtime/
│   ├── lifecycle/
│   ├── supervisor/
│   │
│   ├── ipc/
│   ├── shm/
│   ├── transport/
│   │
│   ├── hal/
│   ├── devices/
│   │
│   ├── state/
│   ├── world/
│   │
│   ├── model/
│   ├── policy/
│   ├── inference/
│   │
│   ├── skill/
│   ├── intent/
│   ├── capability/
│   │
│   ├── safety/
│   ├── control/
│   │
│   ├── record/
│   ├── replay/
│   │
│   ├── config/
│   ├── telemetry/
│   │
│   ├── ros2/
│   └── zenoh/
│
├── services/
│   ├── robotd/
│   ├── modeld/
│   ├── stated/
│   ├── safetyd/
│   ├── recordd/
│   └── updaterd/
│
├── sdk/
│   ├── rust/
│   ├── python/
│   └── cpp/
│
├── sim/
│
├── examples/
│
└── tools/
    └── robotctl/
```

不过第一版千万别全写。

---

# 19. 第一版我只做六件事

这非常重要。

### V0.1

```text
① Runtime
② State
③ Device
④ Skill
⑤ Safety
⑥ Record / Replay
```

然后支持一个 AI model。

整个 demo：

```text
Camera
  ↓
Perception Model
  ↓
World State
  ↓
Agent
  ↓
Skill
  ↓
Intent
  ↓
Safety
  ↓
Controller
  ↓
Robot
```

同时：

```text
         ┌─────────────┐
         │ Episode Log │
         └─────────────┘
                ↑
camera/state/model/skill/action
```

**跑通这个闭环，比实现 100 个 package 重要得多。**

---

# 20. 第一版甚至不需要人形机器人

完全可以：

```text
MuJoCo
+
RobotOS
```

先把：

```text
Simulation
       │
       ▼
 RobotOS HAL
       │
       ├── state
       ├── model
       ├── skill
       ├── safety
       └── control
```

跑通。

然后真机只是换：

```text
SimDevice
     ↓
RealDevice
```

也就是说：

```rust
trait Motor {
    fn state(&self) -> MotorState;
    fn command(&mut self, cmd: MotorCommand);
}
```

下面：

```text
MujocoMotor

DynamixelMotor

EtherCATMotor

CanMotor
```

---

# 21. 真正应该追求的“Hello World”不是 pub/sub

这一点我觉得可以成为项目特色。

ROS Hello World：

```text
talker
listener
```

你的 RobotOS Hello World 应该是：

```rust
#[skill]
async fn wave(ctx: Context) -> Result<()> {
    ctx.robot()
        .arm("right")
        .execute("wave")
        .await?;

    Ok(())
}
```

然后：

```bash
robotctl skills

wave
walk
stand
look
```

运行：

```bash
robotctl run wave
```

Agent：

```text
What can you do?
```

RobotOS：

```json
{
  "skills": [
    "walk",
    "wave",
    "look",
    "pick"
  ]
}
```

于是 Agent 天然能调用。

**这就是 AI-native 和 robotics middleware 的区别。**

---

# 22. 还有一个非常关键的设计：Capability

机器人不要暴露：

```text
15 个 Motor
2 个 Camera
1 个 IMU
```

给 Agent。

Agent 应该看到：

```text
mobility
manipulation
vision
speech
navigation
```

例如：

```text
capability://mobility

skills:
  walk
  turn
  stop

constraints:
  max_speed: 1.2m/s
```

这会让：

```text
Agent ↔ Robot
```

接口非常漂亮。

---

# 23. 第一阶段成功标准不是 Star 数量

而应该设计几个非常残酷的测试。

例如：

### Agent 发疯

```text
Agent:

run forward at 20m/s
```

RobotOS：

```text
SafetyViolation:
velocity_limit
```

---

### VLA 卡死

```text
Policy deadline exceeded
       ↓
watchdog
       ↓
fallback policy
       ↓
safe stop
```

---

### Agent 进程崩溃

```text
Agent 💀

Robot:
still standing safely
```

---

### 网络断开

```text
Cloud 💀

Robot:
local safety
local policy
still alive
```

---

### 模型升级失败

```text
policy-v4
   ↓ crash

rollback

policy-v3
```

---

### 事故复现

```bash
robotctl replay episode-0281
```

看到：

```text
T+12.382 perception
T+12.401 intent
T+12.404 safety clamp
T+12.410 policy
T+12.421 motor
```

如果这些东西做好：

**这个项目就真的不一样了。**

---

# 24. 我最不建议你做的事情

### ❌ 重写 Linux

没有必要。

### ❌ 重写 DDS

没有必要。

### ❌ 一开始兼容 100 种机器人

会死。

### ❌ 一开始做 RViz 替代品

偏离核心。

### ❌ 一开始造新的消息序列化格式

先别造。

### ❌ Rust purity

不要拒绝：

```text
Python
C++
ROS
CUDA
```

### ❌ 把 LLM 放实时控制环

绝对不要。

---

# 25. 你的真正竞争关系

我甚至不会把它定位成：

```text
RobotOS vs ROS2
```

而是：

```text
ROS2
            ┐
Isaac ROS   │
Zenoh       │
ONNX        ├── RobotOS integrates them
TensorRT    │
PyTorch     │
MuJoCo      │
            ┘
```

你做的是上面的：

# **统一机器人运行时语义**

也就是：

```text
Who owns the robot?

What is its state?

What models are running?

What can it do?

What does AI want to do?

Is it safe?

Who gets the GPU?

What happens if something crashes?

What happened 30 seconds ago?

Can I replay it?

Can I replace simulation with hardware?
```

这些问题。

---

# 26. 这也是为什么我认为现在是不错的窗口

Open Robotics 的 2026 技术战略已经明确提出，他们需要加强对 **Physical AI** 的支持，同时希望采用 Rust 等现代工具提升生产系统的 reliability 和 trustworthiness。

Microduck 则已经展示了一个很有意思的极简实例：

```text
Rust
no framework
one workspace

robotd
configd
updaterd
mediad
...
```

并采用 single-writer、安全权集中、非阻塞控制环等设计。

与此同时 Rust 的 ROS2 生态也正在发展，但 `ros2_rust` 当前仍能看到 executor、内存/ABI、性能等生产级问题在持续演进，说明“Rust robotics runtime”这个领域远没有尘埃落定。

所以现在既不是：

> 太早，没人需要。

也不是：

> 太晚，已经被完全占领。

这个时间点其实挺有意思。

---

# 27. 如果让我给这个项目写一句 Slogan

我会选：

> **RobotOS — The Rust runtime for Physical AI.**

或者更强调 AI-native：

> **RobotOS — An AI-native runtime for intelligent machines.**

README 第一屏：

```text
RobotOS

An AI-native robot runtime written in Rust.

Models are first-class.
Skills are first-class.
Safety is non-negotiable.
```

下面直接：

```text
Agent → Intent → Skill → Safety → Policy → Hardware
              ↑
        State / World
```

这个定位我觉得会非常清楚。

---

## 我认为真正值得坚持的四句话

如果这个项目由我来定 architecture principles，我会把下面四条直接写进 `DESIGN.md`：

> **1. AI never owns hardware.**  
> AI 永远不直接拥有硬件。

> **2. Agents produce intents, not motor commands.**  
> Agent 产生意图，而不是电机命令。

> **3. Real-time execution never depends on AI.**  
> 实时系统永远不能依赖 AI 正常工作。

> **4. Everything important is observable and replayable.**  
> 所有重要行为都必须可观测、可记录、可回放。

我认为**这四句话基本就已经构成了这个 Rust AI-native RobotOS 的灵魂。**

而且如果真准备开写，我会建议下一步不要立刻堆代码，而是先把 **RobotOS Architecture v0.1** 定下来：核心抽象、crate 边界、runtime 模型、IPC、实时模型、Skill/Model/Intent/Safety API，以及第一个 MuJoCo demo 的完整执行链路。这个架构一旦定好，后面的 Rust 实现反而会顺很多。

---

# 28. 自主具身智能愿景与实施目标

## 28.1 最终目标

Kinetra 要承载能够理解目标、观察环境、自主规划、执行动作、检查结果并修正计划的机器人。用户提出目标，而不是为机器人逐条安排动作。

例如，用户说“把桌面收拾好”，机器人应识别相关物品、确定处理顺序、调用已有技能，在动作后检查真实结果。抓取失败时应根据新观察调整；无法可靠继续时应停止或求助。是否完成由实际观察和任务条件判断，不能由模型自行宣称。

本目标不保证任意机器人、任意环境和任意任务都可自主完成。能力范围必须由经过验证的设备、感知、技能、任务约束和反馈条件确定。首个闭环先选一个具体平台和一个明确任务。

## 28.2 智能闭环与可信执行闭环

```text
用户目标 / 任务约束
          ↓
自主 Agent ← 上下文组装器 ← 当前状态 / World / 能力 / 任务进度
    ↑           ↑
    │       Memory 检索 ← 历史经验 / 场景知识 / 用户偏好
    ↓
理解目标 → 形成计划 → 选择并调用 Skill
                         ↓
Skill → Intent → Authority → Intent Safety → Policy
      → Command Safety → Device → Verification → Receipt
                                                   ↓
Agent ← 新观察 / 进度 / 成功或失败回执 ← Episode 记录
    ↓
完成 / 调整计划 / 有界重试 / 停止 / 求助
```

自主 Agent 是非实时的上层编排者。Kinetra 保留本地授权、资源约束、安全、执行和验证权。Agent 和模型不得获得设备或执行器句柄；新计划和每个子动作均重新进入可信执行路径。

## 28.3 需要加入：外部大脑与模型桥接

支持通过外部适配器接入 OpenAI GPT 等云端模型，也保留其他云端或本地模型的接入空间。首阶段选择一个明确模型，通过工具调用连接现有 Agent/Skill 契约。

桥接层负责模型请求、工具 schema、参数校验、会话关联、调用期限及回执返回。认证、密钥、网络和模型供应商类型留在集成边界，不进入 core，也不由现有 kinetra-agent 承担传输或认证所有权。云端任务规划与本地 ONNX 感知/策略推理是不同角色，不强行共用同一个后端实现。

只向模型提供当前已授权的技能、状态查询、能力查询和进度查询。拒绝未知技能、越权参数、失效会话和重放请求。网络重试不能重复执行同一物理动作；重复请求需按因果身份识别，返回已有状态或拒绝。

云端超时、模型错误或网络失联不得阻塞本地控制，也不得隐式续期许可。正在执行的任务按已声明的租约、watchdog 和停止策略处理。挂接 GPT 不要求用它替代本地运动控制或感知模型。

## 28.4 需要加入：上下文组装器

“挂载数据”意味着通过明确的数据源和按需查询，将任务相关信息组装为模型可用上下文，而不是让模型直接读取所有内部存储。

上下文应包含当前目标、计划进度、可用能力与限制、必要的机器人状态、相关世界实体以及最近执行结果。每项决策相关观察保留时间、时钟域、版本、来源和有效期；未知、过期、低置信度或冲突信息必须显式标记。坐标系转换必须有明确来源。

图像、音频、点云和张量继续使用有界载荷句柄；外部模型需要数据时，由授权适配器解析并转换为支持的输入。不得将原始流复制到通用状态快照，也不得将全部历史持续堆入提示词。

为上下文设置容量、token、查询次数和时延预算。每次决策记录所采用的状态版本、上下文标识及相关数据引用，便于追踪和复现。传感器信息、外部文档和记忆均为数据，不能替代授权和安全规则。

## 28.5 需要加入：Memory

Memory 分为三类：

| 类别 | 用途 | 示例 |
|---|---|---|
| 任务记忆 | 保存当前目标、计划、尝试与未解决问题 | 已尝试一次抓取，需重新定位 |
| 长期知识 | 保存用户偏好和场景知识 | 物品通常放置的位置 |
| 经验记忆 | 保存有来源的任务条件、动作与结果 | 某种抓取方式在特定条件下失败 |

Episode 是经验记忆的证据来源，但不等于已完成的记忆系统。还需实现经验提取、索引、检索、更新和失效处理。检索结果保留来源 Episode、时间、适用条件和可信程度；模型推测不得直接变成已确认事实。

历史记忆不能冒充当前状态。“杯子通常在桌上”必须通过新观察确认。Memory 不持有执行权限，也不能绕过 Skill、安全或期限检查。

记忆隔离到明确的机器人、用户与任务范围，具备容量和保留策略以及查询、纠错、删除能力。记忆读写和持久化在控制路径之外进行。首阶段可使用简单存储，不预设必须新增向量数据库或独立服务。

## 28.6 需要加入：自主任务协调与结果评估

建立有界的“观察 → 规划 → 行动 → 验证 → 重规划”循环，并提供明确任务状态，例如运行中、等待新观察、恢复中、已完成、已失败、已取消和需要协助。具体公共类型在实现时按工程契约设计。

任务声明完成条件、总期限、最大步骤、最大重试和资源预算。每步检查新鲜状态和能力；失败后判断可以重试、需要改变方案还是必须停止。禁止无限循环、无限模型调用和无界计划展开。

工具调用已接收、命令 ACK、设备停稳和目标完成是不同事实。只有实际反馈满足任务条件，才允许报告对应成功；取消或失败后的安全停止不能改写为任务成功。

多步骤协调复用既有有界 Skill/计划机制。上层计划本身不授予子动作权限，重新规划也不能延长旧许可或复活失效会话。

## 28.7 需要加入：真实机器人闭环

选择具体机器人型号、控制接口和首个任务，完成真实设备 owner、生产入口、反馈采集、校准、物理限位、上电与停机流程。

仿真与硬件共享领域契约，但切换设备不能替代实机验证。需要实测反馈时效、动作完成、受控停止、通信失联、进程退出、设备错误和硬件保护行为。真实视觉任务还需验证相机来源、标定、遮挡和识别不确定性。

现场安全仍依赖驱动保护、机械边界、急停或安全 PLC。运行时补充这些机制，不能替代它们。缺失真实反馈或独立停止证明时，记录物理结果不确定，禁止构造成功回执。

## 28.8 记录与经验反馈

将目标、计划版本、模型身份、结构化决策摘要、上下文/记忆引用、技能调用、执行回执和恢复结果关联到 Episode。记录可观察的决策与工具调用，不要求获取或保存模型内部思维链。

区分原始事实、模型推断与后续经验总结。离线回放不得重新驱动设备。因果回放、原始数据检查和原生模型重跑分别报告验证范围；重新调用云端模型不保证得到相同输出。

首阶段通过人工审阅和可控记忆更新积累经验。自动训练、自动修改策略和自主模型升级属于后续目标，必须继续经过模型验证、部署、回滚和执行权限边界。

## 28.9 当前基础与待实现能力

| 能力 | 本次确认的定位 |
|---|---|
| 领域契约、Skill/Intent、安全、许可、验证与回执 | 已有基础；继续复用 |
| 状态、World、资源、模型与 Episode | 已有基础；自主上下文与记忆仍需集成 |
| 有限视觉仿真与 ONNX 链路 | 已有实现；不能视为真实环境自主任务完成 |
| GPT 外部大脑与工具桥接 | 待实现并验收 |
| 上下文组装与三类 Memory | 待实现并验收 |
| 持续自主任务循环和失败后的重规划 | 待实现并验收 |
| 真实机器人与真实模型联合闭环 | 待选平台、补齐生产接入并实机验收 |

此表是本次愿景补充的基线，不替代后续实际代码、行为测试和实机证据。

2026-10-07 的后续状态见[自主具身智能验收对照](audit-autonomy-coverage-2026-10-07.md)：真实 DeepSeek 已有正常多步仿真和一次反馈驱动恢复的原记录；这不代表 OpenAI/GPT API、完整上下文与三类 Memory、实机或真实相机已验收。原表保留为愿景补充时的基线。

## 28.10 分阶段实施和验收

### 阶段 A：真实模型 + 仿真自主任务

接入一个真实 GPT 模型，在仿真中提供一个有明确完成条件的多步骤任务。Agent 自主查询状态、调用技能并读取回执；注入一次可恢复失败，证明它根据实际反馈调整方案。

验收包括：真实 API 请求和工具调用、实际仿真执行、反馈驱动的重规划、任务成功证据，以及越权、过期状态、重复请求、超时、取消和失联的拒绝或终止行为。不能用硬编码脚本或模拟模型响应代替大脑验收；故障测试可以使用受控替身，并单独标注。

### 阶段 B：上下文与 Memory

加入任务记忆、长期知识和 Episode 经验检索。跨任务调用能检索相关经验；错误或过期记忆被新观察纠正，不影响当前授权与安全判断。

验收包括容量边界、来源关联、任务隔离、纠错与删除、记录重开，以及记忆服务不可用时的明确降级行为。记住一段聊天不等于掌握物理事实。

### 阶段 C：真实机器人 + 真实模型

在选定硬件上完成同一类有限任务：模型自主选择步骤，机器人真实动作，传感器反馈确认结果，并保留完整因果证据。

验收包括正常完成、可恢复失败、取消、云端超时、失联和实机受控停止。分别报告任务结果、物理停止、记录完整性与进程收尾，不能合并为一个笼统“成功”。

### 阶段 D：真实感知与更复杂自主能力

加入真实相机与标定，再逐步扩展多物体任务、场景变化、长期运行、经验迁移和更多机器人。每次扩展有明确能力边界和独立验收，不承诺通用自主能力。

## 28.11 后续 goal 可直接采用的目标

> 在遵守 Kinetra 工程契约的前提下，完成一个可运行、可停止、可验证、可回放的自主具身智能闭环：接入真实 GPT 模型作为任务规划大脑，通过有界上下文与带来源的 Memory 获取相关信息，自主调用现有技能，并根据实际执行反馈调整计划。先在仿真中完成多步骤目标及一次可恢复失败，再完成选定真实机器人上的有限任务和实机故障验收。所有动作必须经过 Skill → Intent → Authority → Intent Safety → Policy → Command Safety → Device → Verification → Receipt；模型和记忆不得直接拥有硬件或执行权限。

实施顺序按阶段 A 至 D 推进。未指定真实机器人时，可推进模型、仿真、上下文和记忆工作；实机相关部分保持待选型，不得假定型号或宣称实机完成。新增目录、crate、依赖和协议边界先按工程契约评审，不因本愿景自动获得实现许可。

完成阶段 A 只代表仿真自主闭环；完成阶段 C 才代表选定真实机器人与真实模型的有限端到端闭环。硬件反馈、安全停止、记录或 API 验收未完成时，整个目标不得标记为完成。

## 28.12 仿真优先的自主学习与技能创作

用户于 2026-10-05 明确选择先用仿真，要求“跳个舞”由大脑理解后自主寻找
参考、学习并执行。目标进一步包括从外部资料创造新动作方案、试演、反馈
修正和跨任务经验复用，而不局限于选择预先写好的技能。通用具身智能是
长期方向，单个舞蹈或有限任务成功不能证明已实现 AGI。

首个拟定身体复用 SimMobileBase，表达适合底座的移动/转向/停顿舞蹈；人的
舞蹈要按身体能力改编。多关节身体、视频理解、在线训练和实机分别验证。
新候选必须通过有界类型、隔离试演、任务作用域发布及原可信执行链；模型
不能生成任意可执行代码、授予权限或修改安全控制器。经验保留原资料与
Episode 来源，重新执行仍需当前状态、安全检查和授权。

详见 [0.9 仿真自主学习与动作创作方案](proposal-0.9-autonomous-learning-simulation.md)。
先完成原 0.8 阶段 A 的持续真实大脑闭环，再推进参考驱动创作、反馈修正、
跨任务经验、视频理解和更广泛泛化。该扩展方案已获项目所有者明确架构认可；本段为实施
目标，不能称为搜索、舞蹈、Memory 或 AGI 已实现的证据。

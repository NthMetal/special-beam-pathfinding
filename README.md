
# Special Beam Pathfinding

![alt text](pathfinding_demo_GaiVU1VV33.gif)



This repo includes a bevy based demo for a pathfinding strategy using the gpu. This is a somewhat niche pathfinding strategy because most pathfinding in games can use either A* Pathfinding (probably most games) or Flow Field Pathfinding (Vampire survivors).

## Pathfinding Algorithms
A* is good, but for hundreds of entities pathfinding to any arbitrary place it becomes pretty slow and can cause some CPU bottlenecks.  
Flow fields are usually used when you want to pathfind for hundreds of things because you only need to calculate the field once per target and all entities can use the field.  
Games like Terraria don't use strict pathfinding at all for most of their enemies, they do a simpler state based approach where an enemy walks left if you're left, walks right if you're right, jumps if you're above them, drops down if you're below them etc.

But what if I want large number of enemies all to somewhat intelligently pathfind to whatever their own target happens to be?

## Parallel Beam Search
Special beam pathfinding is essentially the [parallel beam search algorithm](https://en.wikipedia.org/wiki/Beam_search) applied to pathfinding.

![alt text](image.png)

If I were to summarize the way it works, it's essentially like A* but instead of choosing a single node to expand at a time, it can choose a bigger number of nodes to look at in parallel (the beam width), but the downside to that is the nodes that aren't chosen aren't added to an open set so they can be looked at later, instead they're discarded.
This means that if the current path ever runs into a dead end it can't go back to a previous node where it didn't enter the dead end which A* can do. Making the heuristic that chooses which nodes to expand very important to get right. 


## 5 Steps

I split up the algorithm into 5 steps.

### 1. Init  

![alt text](image-1.png)

init happens only once per run. It takes the starting state, splits it into the number of movements. In the visual example there are 5 movements (unlabeled) for move left, move right, jump left, jump right, and drop down. Confusingly and conveniently the beam width is also chosen to be 5 but I tried my best to split them up into two separate constants:  
```rust
// planner.rs
pub const ACTION_COUNT: u32 = 5;
pub const BEAM_WIDTH: u32 = 5;
```
```wesl
// shared.wesl  
const BEAM_WIDTH: u32 = 5;
const ACTION_COUNT: u32 = 5;
```

Currently there are only 5 active nodes, the other stages expect 25 (BEAM_WIDTH * ACTION_COUNT), but this is only the init step and there's only the starting node (the current position). The other 20 nodes here will be marked as not viable.

### 2. Update

Next comes the update. This stage only serves to update the physics step for every node. This does a pretty basic physics simulation, it tries to keep things pretty simple. There will be inacuracies with whatever physics is being used. Although if your physics is done on the gpu you could do that and have a more accurate simulation. For this demo the actual physics is done on the cpu with avian2d though.

### 3. Pick

![alt text](image-2.png)

The pick stage happens next and it's where we take the 25 (beam_width * action_count) nodes and pick 5 (beam_width) of them. If this is being done after the init, then there's only 5 we can pick. Otherwise there would normally be 25 options.

How they're picked is the important part. If a simple heuristic is used like the distance to the target, then the algorithm will usually just hit a wall and stop. In this example each candidate gets a score, the lower the better based on:  

1. Distance: the squared distance to the target.
2. Travel bonus: minus 4 × the distance moved since the start of the route.
2. Line of sight: the score is multiplied by 8 if the candidate can't see the target.
3. Visited penalty: plus 2,000,000 if the candidate's 32 px region was visited already.
4. Crowding penalty: plus 2,000,000 if another candidate is within 24 px.

I don't have a specific reason for picking these things, or the specific values, I just sorta added stuff and tweeked the values until the behavior looked kinda right. There's probably better set of heuristics to use since some of these add extra memory overhead (though not much) particularly with 4, and 5.

### 4. Split

![alt text](image-3.png)

This stage is where we take the 5 nodes that were picked (BEAM_WIDTH), split each of them into 5 nodes (ACTION_COUNT) similar to the init to end up with 25 new nodes (BEAM_WIDTH*ACTION_COUNT)

This then loops back to update for however many iterations are chosen.

### 5. Finish

This happens after all the loops of update -> pick -> split are done. Out of the 5 (BEAM_WIDTH) last items that were picked, it does a final selection for the best one and builds a path out of that.

## Parallelization

This can be parallelized by using the gpu.
Each entity that has a target runs the algorithm. It's currently spread over 20 frames (EXPANSION_GROUPS) and runs the update->pick->split loop twice per frame (NODES_PER_EXPANSION_GROUP) totalling in 40 (EXPANSION_GROUPS*NODES_PER_EXPANSION_GROUP) total expansions.
The update section is also ran in parallel for all 25 nodes for each entity for each expansion.

That means each entity only checks 1000 possible positions. 50 positions per frame for 20 frames.

Comparing this to A* which at worst case would need to check up to 5^40 nodes if it can't find a path for each entity. Which can be multi threaded, but it can still be very expensive with a larger and larger number of entities.

## Drawbacks

There are several pretty bad drawbacks.  
1. The algorithm doesn't garuntee always finding the best path. The path is often times not optimal.
2. There's a setup cost associated with setting up all the gpu stuff, so it's not best for a few entities with easy paths.
3. GPU Readback is expensive so everything is probably delayed

I'll probably stress this again, A*, Flow Fields, or a state based movement will probably be better for most games.

## Notes

There's an issue with tnua integration: https://github.com/idanarye/bevy-tnua/issues/133 so the file in src\avian_tnua_integration.rs is a copy with a fix applied. It would be nice if a fix pr can be opened for that eventually.

The finding the path part is good, but in the demo the entities might not follow the paths exactly, I probably need a better implementation for that and if physics was done on the gpu completely it might be a little more accurate but that's not part of the demo, and I don't wanna do that because it seems like more trouble than it's worth.

It does require sending all the collider data to the gpu so you can potentially use it for other stuff like gpu physics like i mentioned, shadow maps, particles, environment effects, and more. 

It's also probably not optimized, i'm not a gpu programming professional so I don't know any optimization tricks; I just watch acerola videos sometimes and I could be using push constants or something.

## AI

The algorithm and most of the original code was developed without AI. It was originally made for a private project, and AI was used to essentially pull it out of that project, remove alot of stuff from my project that was integrated into the pathfinding. I also used it to create the egui controls at the top because I can't be assed to learn egui.
No AI images/assets/art have been generated.

## Examples


https://github.com/user-attachments/assets/5cff9c24-aaf5-4d26-ae52-f8c6440b6cbf
<p align="center">
  <em>Example 1: The paths they attempt to follow.</em>
</p>

---

https://github.com/user-attachments/assets/16d399d8-cf28-4c5e-890b-f857929d4678
<p align="center">
  <em>Example 2: Spawning ~1000 entities that pathfind to the player.</em>
</p>

---

https://github.com/user-attachments/assets/f7c06b12-1696-426e-9848-8beb0db39da6
<p align="center">
  <em>Example 3: Spawning 1000 entities that walk around randomly and 1000 entities that fly around randomly.</em>
  <em>Note that each individual entity, picks a random target point and then finds a path to it. So they're not really moving around randomly.</em>
</p>


<img width="1771" height="1245" alt="image" src="https://github.com/user-attachments/assets/17af3a6f-6b30-42e6-a2d0-ebfb5c5efd8b" />
<p align="center">
  <em>Example 4: Renderdoc trace of it running on release build. Spawning 4000 yellow guys (they pick a random spot and pathfind to it). It shows 1017 entity paths being calculated in 783μs (on my 2070)</em>
</p>



## Todo
* Clean up and comment the code properly. I don't wanna use AI to comment it because I feel like it just comments that aren't really useful half the time.

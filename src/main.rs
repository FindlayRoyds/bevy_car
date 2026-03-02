use avian3d::{math::FRAC_PI_2, prelude::*};
use bevy::{ecs::lifecycle::HookContext, prelude::*};

fn main() {
    App::new()
        .insert_resource(Time::<Fixed>::from_hz(256.0)) // Shouldn't need to be so high
        .add_plugins((
            DefaultPlugins,
            PhysicsPlugins::default(),
            PhysicsDebugPlugin,
        ))
        .add_systems(PreStartup, setup_wheel_hooks)
        .add_systems(Startup, setup)
        .add_systems(
            FixedUpdate,
            (
                update_wheel_state,
                apply_movement,
                apply_wheel_suspension,
                apply_wheel_friction,
            )
                .chain(),
        )
        .run();
}

#[derive(Component)]
struct Car;

#[derive(Component)]
#[component(immutable)]
#[require(WheelState, Transform)]
struct Wheel {
    stiffness: f32,
    damping: f32,
    height: f32,

    steering: f32,
    friction: f32,
}
impl Default for Wheel {
    fn default() -> Self {
        Wheel {
            stiffness: 30.0,
            damping: 10.0,
            height: 1.0,

            steering: 0.0,
            friction: 0.25,
        }
    }
}

#[derive(Component, Default, Debug)]
struct WheelState {
    compression: f32,
    compression_velocity: f32,
    surface_point: Vec3,
    surface_normal: Vec3,
    velocity: Vec3,

    normal_force: f32, // Not computed until suspension force system runs

    previous_compression: Option<f32>, // Used to get compression velocity
    previous_surface_point: Option<Vec3>, // Hacky way to get velocity, should be replaced
}

fn setup_wheel_hooks(world: &mut World) {
    world
        .register_component_hooks::<Wheel>()
        .on_insert(|mut world, HookContext { entity, .. }| {
            let wheel = world.get::<Wheel>(entity).unwrap(); // Component will exist on entity
            let height = wheel.height;
            let parent = world
                .get::<ChildOf>(entity)
                .expect("Wheel component should have a parent")
                .0;

            world.commands().entity(entity).insert(
                RayCaster::new(Vec3::ZERO, Dir3::NEG_Y)
                    .with_max_hits(1)
                    .with_max_distance(height)
                    .with_query_filter(SpatialQueryFilter::from_excluded_entities([parent])),
            );
        });
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // Ground
    commands.spawn((
        RigidBody::Static,
        Collider::cylinder(50.0, 0.1),
        Mesh3d(meshes.add(Cylinder::new(50.0, 0.1))),
        MeshMaterial3d(materials.add(Color::WHITE)),
    ));

    // Bumps
    for i in 0..5 {
        commands.spawn((
            RigidBody::Static,
            Collider::cylinder(0.5, 4.0),
            Mesh3d(meshes.add(Cylinder::new(0.5, 4.0))),
            Transform::from_xyz(0.0, 0.0, 5.0 * i as f32 - 25.0)
                .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
            MeshMaterial3d(materials.add(Color::WHITE)),
        ));
    }

    // Bumps
    commands.spawn((
        RigidBody::Static,
        Collider::cylinder(0.5, 4.0),
        Mesh3d(meshes.add(Cylinder::new(0.5, 4.0))),
        Transform::from_xyz(0.0, 0.0, 0.0)
            .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
        MeshMaterial3d(materials.add(Color::WHITE)),
    ));
    commands.spawn((
        RigidBody::Static,
        Collider::cuboid(4.0, 0.5, 4.0),
        Mesh3d(meshes.add(Cuboid::new(4.0, 0.5, 4.0))),
        Transform::from_xyz(0.0, 0.0, 4.0),
        MeshMaterial3d(materials.add(Color::WHITE)),
    ));

    // Car
    let car_size = Vec3::new(2.0, 0.5, 3.0);
    commands.spawn((
        RigidBody::Dynamic,
        Car,
        Collider::cuboid(car_size.x, car_size.y, car_size.z),
        Transform::from_xyz(0.0, 4.0, 0.0),
        Mesh3d(meshes.add(Cuboid::from_size(car_size))),
        MeshMaterial3d(materials.add(Color::srgb_u8(124, 144, 255))),
        children![
            (
                Wheel {
                    steering: 0.5,
                    ..default()
                },
                Transform::from_xyz(0.7, 0.0, -1.2),
            ),
            (
                Wheel {
                    steering: 0.5,
                    ..default()
                },
                Transform::from_xyz(-0.7, 0.0, -1.2)
            ),
            (Wheel::default(), Transform::from_xyz(0.7, 0.0, 1.2)),
            (Wheel::default(), Transform::from_xyz(-0.7, 0.0, 1.2))
        ],
    ));

    // Light
    commands.spawn((
        PointLight {
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(4.0, 8.0, 4.0),
    ));

    // Camera
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(-2.5, 4.5, 9.0).looking_at(Vec3::ZERO, Dir3::Y),
    ));
}

fn update_wheel_state(
    mut wheels: Query<(&Wheel, &mut WheelState, &RayHits, &RayCaster)>,
    time: Res<Time>,
) {
    for (wheel, mut state, ray_hits, ray) in wheels.iter_mut() {
        let ray_hit = ray_hits.get(0);
        let distance = ray_hit.map_or(wheel.height, |hit| hit.distance);
        let hit_normal = ray_hit.map_or(Vec3::Y, |hit| hit.normal);

        let hit_point = ray.global_origin() + distance * ray.global_direction();
        let compression = wheel.height - distance;

        let previous_hit_point = if state.previous_surface_point.is_some() {
            state.surface_point
        } else {
            hit_point
        };
        let previous_compression = if state.previous_compression.is_some() {
            state.compression
        } else {
            compression
        };

        let velocity = (hit_point - previous_hit_point) / time.delta_secs();
        let compression_velocity = (compression - previous_compression) / time.delta_secs();

        state.surface_point = hit_point;
        state.previous_surface_point = Some(previous_hit_point);
        state.surface_normal = hit_normal;
        state.velocity = velocity;
        state.compression = compression;
        state.previous_compression = Some(previous_compression);
        state.compression_velocity = compression_velocity;
    }
}

fn apply_wheel_suspension(
    mut wheels: Query<(&Wheel, &mut WheelState, &GlobalTransform, &ChildOf)>,
    mut parents: Query<Forces>,
) {
    fn spring_force(stiffness: f32, damping: f32, x: f32, x_velocity: f32) -> f32 {
        let spring_force = stiffness * x;
        let damping_force = (damping * x_velocity).max(0.0);
        spring_force + damping_force
    }

    for (wheel, mut state, global_transform, child_of) in wheels.iter_mut() {
        let mut parent_forces = parents
            .get_mut(child_of.0)
            .expect("Wheel's parent should be a rigid body");

        let force = spring_force(
            wheel.stiffness,
            wheel.damping,
            state.compression,
            state.compression_velocity,
        ) * state.surface_normal; // Could cause issues until we shape cast and this points towards center of the tire

        parent_forces.apply_force_at_point(force, global_transform.translation());
        state.normal_force = force.length();
    }
}

fn apply_wheel_friction(
    wheels: Query<(&Wheel, &WheelState, &GlobalTransform, &ChildOf)>,
    mut parents: Query<Forces>,
) {
    for (wheel, state, global_transform, child_of) in wheels {
        let mut parent_forces = parents
            .get_mut(child_of.0)
            .expect("Wheel's parent should be a rigid body");

        let horizontal_velocity = state.velocity.dot(global_transform.right().as_vec3());
        let force =
            -horizontal_velocity * wheel.friction * state.normal_force * global_transform.right();

        parent_forces.apply_force_at_point(force, state.surface_point);
    }
}

fn apply_movement(
    mut wheels: Query<(&mut Transform, &Wheel), Without<Car>>,
    car: Single<(Forces, &Transform), With<Car>>,
    keyboard: Res<ButtonInput<KeyCode>>,
) {
    let (mut forces, transform) = car.into_inner();

    let forward = transform.forward().as_vec3();

    let drive_force = 20.0;

    if keyboard.pressed(KeyCode::KeyW) {
        forces.apply_force(forward * drive_force);
    }
    if keyboard.pressed(KeyCode::KeyS) {
        forces.apply_force(-forward * drive_force);
    }

    let mut turn = 0.0;
    if keyboard.pressed(KeyCode::KeyA) {
        turn += 1.0;
    } else if keyboard.pressed(KeyCode::KeyD) {
        turn -= 1.0;
    }

    for (mut wheel_transform, wheel) in wheels.iter_mut() {
        *wheel_transform =
            wheel_transform.with_rotation(Quat::from_rotation_y(FRAC_PI_2 * turn * wheel.steering));
    }
}

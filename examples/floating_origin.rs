use bevy::{color::palettes, prelude::*};
use bevy_editor_cam::controller::projections::PerspectiveSettings;
use bevy_editor_cam::controller::zoom::ZoomLimits;
use bevy_editor_cam::prelude::*;
use indoc::formatdoc;

const ORIGIN_RESET_DISTANCE: f32 = 1.0e6;

#[derive(Resource, Default)]
struct WorldOffset {
    accumulated: Vec3,
}

#[derive(Component, Reflect, Default)]
#[reflect(Component)]
struct FloatingOrigin;

#[derive(Component, Reflect)]
#[reflect(Component)]
struct BigSpaceDebugText;

#[derive(Component, Reflect)]
#[reflect(Component)]
struct FunFactText;

#[derive(Component, Reflect)]
#[reflect(Component)]
struct ScaledSphere {
    diameter: f32,
}

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, MeshPickingPlugin))
        .add_plugins(DefaultEditorCamPlugins)
        .insert_resource(ClearColor(Color::BLACK))
        .insert_resource(AmbientLight {
            color: Color::WHITE,
            brightness: 20.0,
            ..default()
        })
        .insert_resource(WorldOffset::default())
        .register_type::<FloatingOrigin>()
        .register_type::<BigSpaceDebugText>()
        .register_type::<FunFactText>()
        .register_type::<ScaledSphere>()
        .add_systems(Startup, (setup, ui_setup))
        .add_systems(PreUpdate, (enforce_floating_origin, ui_text_system))
        .run();
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(0.0, 0.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
        Projection::Perspective(PerspectiveProjection {
            near: 1e-18,
            ..default()
        }),
        FloatingOrigin::default(),
        EditorCam {
            zoom_limits: ZoomLimits {
                min_size_per_pixel: 1e-20,
                ..Default::default()
            },
            perspective: PerspectiveSettings {
                near_clip_limits: 1e-20..0.1,
                ..Default::default()
            },
            ..Default::default()
        },
        Name::new("Floating Origin Camera"),
    ));

    let mesh_handle = meshes.add(Sphere::new(0.5).mesh().ico(32).unwrap());
    let matl_handle = materials.add(StandardMaterial {
        base_color: Color::Srgba(palettes::basic::BLUE),
        perceptual_roughness: 0.8,
        reflectance: 1.0,
        ..default()
    });

    let mut translation = Vec3::ZERO;
    for i in -16..=27 {
        let j = 10_f32.powf(i as f32);
        let k = 10_f32.powf((i - 1) as f32);
        translation.x += j / 2.0 + k;
        translation.y = j / 2.0;

        commands.spawn((
            Mesh3d(mesh_handle.clone()),
            MeshMaterial3d(matl_handle.clone()),
            Transform::from_scale(Vec3::splat(j)).with_translation(translation),
            ScaledSphere { diameter: j },
            Name::new(format!("Sphere @ 1e{i}")),
        ));
    }

    commands.spawn((
        DirectionalLight {
            illuminance: 10_000.0,
            ..default()
        },
        Transform::default(),
        Name::new("Sunlight"),
    ));
}

fn ui_setup(mut commands: Commands) {
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: 18.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            margin: UiRect::all(Val::Px(20.0)),
            ..Default::default()
        },
        BigSpaceDebugText,
        Name::new("Floating Origin Debug"),
    ));
    commands.spawn((
        Text::new(""),
        TextFont {
            font_size: 52.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            margin: UiRect::all(Val::Px(20.0)),
            ..Default::default()
        },
        FunFactText,
        Name::new("Floating Origin Fun Fact"),
    ));
}

fn enforce_floating_origin(
    mut origin_query: Query<&mut Transform, With<FloatingOrigin>>,
    mut others: Query<&mut Transform, (Without<FloatingOrigin>, Without<Node>)>,
    mut offset: ResMut<WorldOffset>,
) {
    let Ok(mut origin_transform) = origin_query.single_mut() else {
        return;
    };
    let distance = origin_transform.translation.length();
    if distance < ORIGIN_RESET_DISTANCE {
        return;
    }

    let shift = origin_transform.translation;
    origin_transform.translation = Vec3::ZERO;
    offset.accumulated += shift;

    for mut transform in others.iter_mut() {
        transform.translation -= shift;
    }
}

#[allow(clippy::too_many_arguments)]
fn ui_text_system(
    mut debug_text: Query<&mut Text, (With<BigSpaceDebugText>, Without<FunFactText>)>,
    mut fun_text: Query<&mut Text, (With<FunFactText>, Without<BigSpaceDebugText>)>,
    origin_query: Query<&Transform, With<FloatingOrigin>>,
    spheres: Query<(&Transform, &ScaledSphere), Without<FloatingOrigin>>,
    offset: Res<WorldOffset>,
) {
    let Ok(origin_transform) = origin_query.single() else {
        return;
    };

    let local = origin_transform.translation;
    let world = offset.accumulated + local;

    if let Ok(mut text) = debug_text.single_mut() {
        *text = Text::new(formatdoc!(
            "
            累积偏移: {x:.3e}, {y:.3e}, {z:.3e}
            相机局部坐标: {lx:.3e}, {ly:.3e}, {lz:.3e}
            实际世界坐标: {wx:.3e}, {wy:.3e}, {wz:.3e}
            与世界原点距离: {dist:.3e}",
            x = offset.accumulated.x,
            y = offset.accumulated.y,
            z = offset.accumulated.z,
            lx = local.x,
            ly = local.y,
            lz = local.z,
            wx = world.x,
            wy = world.y,
            wz = world.z,
            dist = world.length()
        ));
    }

    if let Ok(mut text) = fun_text.single_mut() {
        if let Some((diameter, distance)) = nearest_sphere(local, &spheres) {
            let (fact_dia, fact) = closest(diameter);
            let multiple = diameter / fact_dia;
            *text = Text::new(format!(
                "最近的球体直径约为 {diameter:.0e} m，距相机 {distance:.0e} m\n约为 {multiple:.1} 倍的{fact}"
            ));
        } else {
            *text = Text::new("附近没有球体".to_owned());
        }
    }
}

fn nearest_sphere(
    origin_local: Vec3,
    spheres: &Query<(&Transform, &ScaledSphere), Without<FloatingOrigin>>,
) -> Option<(f32, f32)> {
    spheres
        .iter()
        .map(|(transform, sphere)| {
            let center = transform.translation;
            let distance = (center - origin_local).length();
            (sphere.diameter, distance.max(0.0))
        })
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
}

fn closest(diameter: f32) -> (f32, &'static str) {
    let items = [
        (8.8e26, "可观测宇宙直径"),
        (9e25, "Hercules-Corona Borealis 长城长度"),
        (1e24, "本地超星系团直径"),
        (9e22, "本星系群直径"),
        (1.4e21, "银河系直径"),
        (1.4e19, "银心到太阳系距离"),
        (1.5e17, "半人马座α星到太阳距离"),
        (1.5e13, "太阳到冥王星距离"),
        (1.4e12, "土星公转半径"),
        (3.5e11, "木星公转半径"),
        (1.5e11, "地球公转半径"),
        (1.4e9, "太阳直径"),
        (6.8e6, "地球直径"),
        (3.5e6, "火星直径"),
        (3.5e3, "珠穆朗玛峰基底直径"),
        (6.4e3, "大型城市直径"),
        (5.0e2, "足球场长度"),
        (9.0e1, "波音 747 翼展"),
        (1.8e0, "成年人的身高"),
        (1.6e-1, "笔记本电脑长度"),
        (1.0e-2, "葡萄直径"),
        (1.0e-3, "蚂蚁长度"),
        (1.0e-5, "人类头发直径"),
        (1.0e-7, "病毒直径"),
        (1.0e-10, "原子直径"),
    ];

    items
        .into_iter()
        .min_by(|a, b| {
            let da = (diameter - a.0).abs();
            let db = (diameter - b.0).abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or((1.0, "未知尺度"))
}

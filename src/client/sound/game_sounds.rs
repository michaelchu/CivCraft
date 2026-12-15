//! Civ III's interface, event and ambience sounds.

macro_rules! game_sounds {
    ($($(#[$note:meta])* $name:ident $key:literal $path:literal)*) => {
        /// One sound that belongs to no unit, used where
        /// `Conquests/Civ3Conquests.exe` plays it.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum GameSound { $($(#[$note])* $name),* }

        impl GameSound {
            #[cfg(feature = "desktop-audio")]
            pub(in crate::client) const ALL: &[Self] = &[$(Self::$name),*];

            /// Its entry in the audio catalog, and the installed file.
            #[cfg(feature = "desktop-audio")]
            pub(in crate::client) fn source(self) -> (&'static str, &'static str) {
                match self { $(Self::$name => ($key, $path)),* }
            }

            #[cfg(test)]
            pub(in crate::client) fn name(self) -> &'static str {
                match self { $(Self::$name => stringify!($name)),* }
            }
        }
    };
}

game_sounds! {
    EraArrow "ui.era_arrow" "Sounds/Button1.wav"
    ButtonOk "ui.ok" "Sounds/Button OK.wav"
    /// The space before the extension is the installed name.
    ButtonCancel "ui.cancel" "Sounds/ButtonCancelX .wav"
    UnitOrder "ui.unit_order" "Sounds/Green Button.wav"
    Check "ui.check" "Sounds/Check.wav"
    Select "ui.select" "Sounds/Select.wav"
    Select2 "ui.select2" "Sounds/Select2.wav"
    /// An entry picked from a drop-down list.
    Picked "ui.picked" "Sounds/Cool.wav"
    /// The pointer moves on to another row or entry.
    PointAt "ui.point_at" "Sounds/Grid.wav"
    ClearTable "ui.clear_table" "Sounds/Arrows.wav"
    AddLeader "ui.add_leader" "Sounds/Ring2.wav"
    SelectText "ui.select_text" "Sounds/SelectText.wav"
    SliderUp "ui.slider_up" "Sounds/SliderUp.wav"
    SliderDown "ui.slider_down" "Sounds/SliderDown.wav"
    PaperTurn "ui.page" "Sounds/PaperTurn.wav"
    PopupInfo "ui.popup_info" "Sounds/PopupInfo.wav"
    PopupAdvisor "ui.popup_advisor" "Sounds/PopupAdvisor.wav"
    PopupConsole "ui.popup_console" "Sounds/PopupConsole.wav"
    MiniMap "ui.minimap" "Sounds/MiniMap.wav"
    /// The spaceship is not ready to launch.
    Buzzer "ui.refused" "Sounds/Buzzer.wav"
    MorphText "ui.remark" "Sounds/MorphText.wav"
    SelectCulture "ui.select_culture" "Sounds/SelectCulture.wav"
    CityView "event.city_view" "Sounds/City View.wav"
    WhatToBuild "event.what_to_build" "Sounds/WhatToBuild.wav"
    Village "hut" "Sounds/Hut.wav"
    EraChange "event.era_change" "Sounds/Era Change.wav"
    /// A bombarding shot landing: a hit, a miss on land and one in water.
    ShotHit "event.shot_hit" "Art/Animations/Trajectory/Hit.wav"
    ShotMissLand "event.shot_miss_land" "Art/Animations/Trajectory/MissLand.wav"
    ShotMissWater "event.shot_miss_water" "Art/Animations/Trajectory/MissWater.wav"
    SamAttack "event.sam_attack" "Art/Animations/SAM/SAMAttack.wav"
    SdiLaser "event.sdi_laser" "Art/Animations/SDI/Laser.wav"
    Wonder "event.wonder" "Sounds/Wonder.wav"
    LoveTheKing "event.love_the_king" "Sounds/LoveTheKing.wav"
    CityTile "ui.city_tile" "Sounds/resources.wav"
    BagOfMoney "event.money" "Sounds/BagOMoney.wav"
    /// The pointer leaves a component of the spaceship.
    SpaceshipIn "event.spaceship_in" "Sounds/SpaceFadeIn.wav"
    /// The pointer reaches a component of the spaceship.
    SpaceshipOut "event.spaceship_out" "Sounds/SpaceFadeOut.wav"
    SpaceshipSelect "event.spaceship_select" "Sounds/SpaceSelect.wav"
    SpaceshipLaunch "event.spaceship_launch" "Sounds/SpaceLaunch.wav"
    Cricket "ambience.cricket" "Sounds/Ambience Sfx/Cricket.wav"
    Eagle "ambience.eagle" "Sounds/Ambience Sfx/Eagle.wav"
    Hawk "ambience.hawk" "Sounds/Ambience Sfx/Hawk.wav"
    Meadowlark "ambience.meadowlark" "Sounds/Ambience Sfx/Meadowlark.wav"
    Oriole "ambience.oriole" "Sounds/Ambience Sfx/Oriole.wav"
    Skylark "ambience.skylark" "Sounds/Ambience Sfx/Skylark.wav"
    Woodlark "ambience.woodlark" "Sounds/Ambience Sfx/Woodlark.wav"
    Wolf "ambience.wolf" "Sounds/Ambience Sfx/wolf1.wav"
}

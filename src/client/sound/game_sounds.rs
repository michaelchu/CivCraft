//! Civ III's interface, event and ambience sounds.

macro_rules! game_sounds {
    ($($(#[$note:meta])* $name:ident $key:literal $path:literal)*) => {
        /// One sound that belongs to no unit. The program names these files but
        /// not when they play: each use is our choice, made from its file name.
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
    Button "ui.button" "Sounds/Button1.wav"
    ButtonOk "ui.ok" "Sounds/Button OK.wav"
    /// The space before the extension is the installed name.
    ButtonCancel "ui.cancel" "Sounds/ButtonCancelX .wav"
    GreenButton "ui.start" "Sounds/Green Button.wav"
    Check "ui.check" "Sounds/Check.wav"
    Select "ui.select" "Sounds/Select.wav"
    SelectRow "ui.select_row" "Sounds/Select2.wav"
    SelectText "ui.select_text" "Sounds/SelectText.wav"
    Hover "ui.hover" "Sounds/Mouseover1.wav"
    SliderUp "ui.slider_up" "Sounds/SliderUp.wav"
    SliderDown "ui.slider_down" "Sounds/SliderDown.wav"
    WindowUp "ui.window_up" "Sounds/Window Up.wav"
    WindowDown "ui.window_down" "Sounds/Window Dwn.wav"
    PaperTurn "ui.page" "Sounds/PaperTurn.wav"
    PopupInfo "ui.popup_info" "Sounds/PopupInfo.wav"
    PopupAdvisor "ui.popup_advisor" "Sounds/PopupAdvisor.wav"
    PopupConsole "ui.popup_console" "Sounds/PopupConsole.wav"
    MiniMap "ui.minimap" "Sounds/MiniMap.wav"
    Buzzer "ui.refused" "Sounds/Buzzer.wav"
    EndTurn "ui.end_turn" "Sounds/EnterTurn.wav"
    MorphText "ui.remark" "Sounds/MorphText.wav"
    MorphBuilding "event.hurried" "Sounds/MorphBuilding.wav"
    SelectCulture "ui.select_culture" "Sounds/SelectCulture.wav"
    SelectImprovement "ui.select_improvement" "Sounds/SelectImprovement.wav"
    MilitaryAdvisor "ui.military" "Sounds/military.wav"
    CityView "event.city_view" "Sounds/City View.wav"
    CityFortress "event.city_fortress" "Sounds/City Fortress.wav"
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
    BarbarianRaid "event.barbarian_raid" "Sounds/Barbarian Raid.wav"
    Resources "event.resources" "Sounds/resources.wav"
    BagOfMoney "event.money" "Sounds/BagOMoney.wav"
    SpaceshipIn "event.spaceship_in" "Sounds/SpaceFadeIn.wav"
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

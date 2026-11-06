use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, row, space};
use iced::window::Settings as WindowSettings;
use iced::{Alignment, Element, Length, Task, Theme};
use super::views;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Counter,
    Settings,
    About,
}

pub struct Application {
    current_screen: Screen,
    counter_value: i32,
    current_theme: Theme,
}

#[derive(Debug, Clone)]
pub enum Message {
    NavigateTo(Screen),
    Increment,
    Decrement,
    Reset,
    ThemeChanged(Theme),
}

impl Default for Application {
    fn default() -> Self {
        Self {
            current_screen: Screen::Counter,
            counter_value: 0,
            current_theme: Theme::Dark,
        }
    }
}

pub fn create(win_settings: WindowSettings) -> iced::Result {
    iced::application(
        Application::default,
        Application::update,
        Application::view,
    )
    .title(Application::title)
    .theme(Application::theme)
    .window(win_settings)
    .run()
}

impl Application {
    pub fn title(&self) -> String {
        match self.current_screen {
            Screen::Counter => "Iced App - Counter".to_string(),
            Screen::Settings => "Iced App - Settings".to_string(),
            Screen::About => "Iced App - About".to_string(),
        }
    }

    pub fn theme(&self) -> Theme {
        self.current_theme.clone()
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::NavigateTo(screen) => {
                self.current_screen = screen;
            }
            Message::Increment => self.counter_value += 1,
            Message::Decrement => self.counter_value -= 1,
            Message::Reset => self.counter_value = 0,
            Message::ThemeChanged(theme) => self.current_theme = theme,
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, Message> {
        // Navigation bar buttons
        let nav_bar = row![
            button("Counter").on_press(Message::NavigateTo(Screen::Counter)),
            button("Settings").on_press(Message::NavigateTo(Screen::Settings)),
            button("About").on_press(Message::NavigateTo(Screen::About)),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        // Dynamic view content matching current screen state
        let dynamic_content: Element<'_, Message> = match self.current_screen {
            Screen::Counter => views::counter::view(self.counter_value),
            Screen::Settings => views::settings::view(&self.current_theme),
            Screen::About => views::about::view(),
        };

        // Main app container wrapper
        let main_layout = column![
            nav_bar,
            space().height(20),
            container(dynamic_content)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Center)
                .align_y(Vertical::Center),
        ]
        .padding(20)
        .align_x(Alignment::Center);

        main_layout.into()
    }
}
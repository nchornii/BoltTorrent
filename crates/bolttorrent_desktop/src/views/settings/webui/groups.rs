//! The four groups of the Web UI: the server, signing in, security, a name on the internet.

use super::*;

impl SettingsView {
    /// The server: on or off, whether it runs, who can connect, its port and its certificate.
    pub(super) fn web_server(
        &mut self,
        view: &WebUiView,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        let s = &view.settings;
        let st = &view.status;
        let d = WebUiSettings::default();
        let air = self.air_on(cx);
        let enable = self
            .web_switch(
                "set-web-on",
                |s| &mut s.enabled,
                s,
                L("Turn on the Web UI", "Включить веб-интерфейс"),
                &ui::and_air(
                    air,
                    L(
                        "The same page and WebAPI as qBittorrent's.",
                        "Та\u{a0}же страница и\u{a0}тот\u{a0}же WebAPI, что у\u{a0}qBittorrent",
                    ),
                    L(
                        "Torrents seeded through the VPN are listed too, and their rules still apply.",
                        "Раздачи через VPN тоже видны, и\u{a0}их правила действуют",
                    ),
                ),
                p,
                window,
                cx,
            )
            .keywords("webui web ui webapi qbittorrent vuetorrent sonarr radarr remote удалённый")
            .help(Term::WebUi);

        let running = s.enabled && !st.listening.is_empty();
        let (state_text, state_error) = if !s.enabled {
            (L("Off", "Выключен").to_owned(), None)
        } else if let (Some(e), false) = (&st.error, st.listening.is_empty()) {
            let e = crate::present::engine_text(e);
            (
                String::new(),
                Some(Lf!(
                    "Works with the old certificate. The new one is not in use: {e}",
                    "Работает со\u{a0}старым сертификатом. Новый не\u{a0}используется: {e}",
                )),
            )
        } else if let Some(e) = &st.error {
            let e = crate::present::engine_text(e);
            (String::new(), Some(Lf!("Not running: {e}", "Не\u{a0}работает: {e}")))
        } else if !running {
            (L("Starting…", "Запускается…").to_owned(), None)
        } else {
            (
                Lf!(
                    "Running. On this computer: {url}",
                    "Работает. На этом компьютере: {url}",
                    url = view.url,
                ),
                None,
            )
        };
        let url = view.url.clone();
        // Nothing answers at the address while it is off or not listening yet.
        let mut open = ui::button_if(
            "set-web-open",
            Some("external-link"),
            L("Open Web UI", "Открыть веб-интерфейс"),
            running,
            p,
        );
        if running {
            open = open.on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)));
        }
        let status = ui::Row::new("set-web-state", L("Status", "Состояние"))
            .hint(state_text)
            .error(state_error)
            .keywords("listening address url адрес")
            .control(open)
            .below_all(advices(self.web_advice(view, p, cx), p));

        let mut choices: Vec<String> = view
            .addresses
            .iter()
            .map(|a| {
                if a.address == "*" {
                    if air {
                        L("Any device, but not through the VPN", "С любого устройства, но не через VPN").to_owned()
                    } else {
                        L("Any device", "С любого устройства").to_owned()
                    }
                } else if a.address == "127.0.0.1" {
                    L("Only this computer", "Только с этого компьютера").to_owned()
                } else if a.address == "::1" {
                    L("Only this computer, IPv6", "Только с этого компьютера, IPv6").to_owned()
                } else if a.air {
                    format!("{} · {} · VPN", a.address, a.adapter)
                } else if a.adapter.is_empty() {
                    a.address.clone()
                } else {
                    format!("{} · {}", a.address, a.adapter)
                }
            })
            .collect();
        let mut values: Vec<String> = view.addresses.iter().map(|a| a.address.clone()).collect();
        if !values.contains(&s.address) {
            values.push(s.address.clone());
            choices.push(s.address.clone());
        }
        let chosen = values.iter().position(|v| *v == s.address).unwrap_or(0);
        let pick: OnPick<Self> = Rc::new(move |this: &mut Self, i, _, cx| {
            let Some(v) = values.get(i).cloned() else {
                return;
            };
            this.save_web(cx, None, move |s| s.address = v);
        });
        let open_menu = self.menus.open == Some("set-web-addr");
        let address_list = select(
            "set-web-addr",
            &choices,
            chosen,
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            pick,
            open_menu,
        );
        let d_addr = d.address.clone();
        let address = ui::Row::new("set-web-addr-row", L("Who can connect", "Откуда можно подключиться"))
            .hint(L(
                "A phone needs “Any device”. One address: only over that network.",
                "Телефону нужно «С любого устройства». Отдельный адрес: только через эту сеть",
            ))
            .keywords("address interface listen слушать адрес интерфейс")
            .control(address_list)
            .changed(
                s.address != d.address,
                cx.listener(move |this, _, _, cx| {
                    let a = d_addr.clone();
                    this.save_web(cx, None, move |s| s.address = a)
                }),
            );
        let port = self.form_field(
            WebBox::Port,
            L("Web UI port", "Порт веб-интерфейса"),
            L(
                "From 1024 to 65535. qBittorrent usually has 8080.",
                "От 1024 до 65535. В qBittorrent обычно 8080",
            )
            .to_owned(),
            "8080",
            Look::Num(""),
            None,
            s,
            p,
            window,
            cx,
        );
        let upnp = self.web_switch(
            "set-web-upnp",
            |s| &mut s.upnp,
            s,
            L(
                "Forward the port on the router",
                "Пробрасывать порт на роутере",
            ),
            &ui::and_air(
                air,
                L(
                    "UPnP / NAT-PMP, while port forwarding is on in Network.",
                    "UPnP / NAT-PMP, пока проброс портов включён в\u{a0}разделе «Сеть»",
                ),
                L("Never through the VPN's adapter.", "Никогда через адаптер VPN"),
            ),
            p,
            window,
            cx,
        )
        .help(Term::Upnp);
        let https = self
            .web_switch(
                "set-web-https",
                |s| &mut s.https,
                s,
                L("Use HTTPS", "Использовать HTTPS"),
                L(
                    "A certificate and its key in PEM files (for example from Let's Encrypt).",
                    "Сертификат и ключ в\u{a0}файлах PEM (например, от Let's Encrypt)",
                ),
                p,
                window,
                cx,
            )
            .keywords("https tls ssl certificate сертификат")
            .help(Term::Https);
        let https_open = s.https || self.web.opened == Some("set-web-https");
        let cert = self.form_field(
            WebBox::Cert,
            L("Certificate", "Сертификат"),
            L(
                "Path to the .pem or .crt file.",
                "Путь к\u{a0}файлу .pem или .crt",
            )
            .to_owned(),
            "C:\\certs\\fullchain.pem",
            Look::Text(300.),
            Some(https_open),
            s,
            p,
            window,
            cx,
        );
        let key = self.form_field(
            WebBox::Key,
            L("Key", "Ключ"),
            L(
                "Path to the private key file.",
                "Путь к\u{a0}файлу закрытого ключа",
            )
            .to_owned(),
            "C:\\certs\\privkey.pem",
            Look::Text(300.),
            Some(https_open),
            s,
            p,
            window,
            cx,
        );
        ui::Group::new(L("Web UI", "Веб-интерфейс"))
            .icon("globe")
            .about(L(
                "Control BoltTorrent from a browser, a phone or programs made for qBittorrent: VueTorrent, Sonarr, Radarr",
                "Управление BoltTorrent из браузера, с телефона и из программ для qBittorrent: VueTorrent, Sonarr, Radarr",
            ))
            .row(enable)
            .row(status)
            .row(address)
            .row(port)
            .rows([https, cert, key])
            .rows([upnp])
    }

    /// Signing in: the name, the password, who needs none, and how many tries there are.
    pub(super) fn web_sign_in(
        &mut self,
        view: &WebUiView,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        let s = &view.settings;
        let user = self.form_field(
            WebBox::User,
            L("User name", "Имя пользователя"),
            L("At least 3 characters.", "Не короче 3 символов").to_owned(),
            "admin",
            Look::Text(180.),
            None,
            s,
            p,
            window,
            cx,
        );
        let pass = self.form_field(
            WebBox::Pass,
            L("Password", "Пароль"),
            if view.has_password {
                L(
                    "Set. Type a new one to change it; only its hash is kept.",
                    "Задан. Введите новый, чтобы сменить; хранится только его хеш",
                )
                .to_owned()
            } else {
                L(
                    "At least 6 characters; only its hash is kept.",
                    "Не короче 6 символов; хранится только его хеш",
                )
                .to_owned()
            },
            if view.has_password {
                "••••••"
            } else {
                ""
            },
            Look::Text(180.),
            None,
            s,
            p,
            window,
            cx,
        );
        let local = self.web_switch(
            "set-web-local",
            |s| &mut s.bypass_local_auth,
            s,
            L(
                "No sign-in for this computer",
                "Без входа с\u{a0}этого компьютера",
            ),
            L(
                "Requests from 127.0.0.1 skip the password. Any program on this computer gets full control.",
                "Запросы с\u{a0}127.0.0.1 обходятся без пароля. Полный доступ получит любая программа на этом компьютере",
            ),
            p,
            window,
            cx,
        );
        let wl = self.web_switch(
            "set-web-wl",
            |s| &mut s.bypass_whitelist_enabled,
            s,
            L(
                "No sign-in for these subnets",
                "Без входа из этих подсетей",
            ),
            L(
                "For example your home network. Behind a reverse proxy, only its trusted list decides who the client is.",
                "Например, домашняя сеть. За обратным прокси клиента определяет только список доверенных прокси",
            ),
            p,
            window,
            cx,
        );
        let wl_row = self.form_field(
            WebBox::Whitelist,
            L("Subnets", "Подсети"),
            L("Separated by commas.", "Через запятую").to_owned(),
            "192.168.1.0/24",
            Look::Text(240.),
            Some(s.bypass_whitelist_enabled),
            s,
            p,
            window,
            cx,
        );
        let fails = self.form_field(
            WebBox::MaxFail,
            L(
                "Ban after failed sign-ins",
                "Блокировать после неудачных входов",
            ),
            L(
                "How many wrong passwords in a row ban the address. 0: never.",
                "Сколько неверных паролей подряд блокируют адрес. 0: никогда",
            )
            .to_owned(),
            "5",
            Look::Num(""),
            None,
            s,
            p,
            window,
            cx,
        );
        let ban = self.form_field(
            WebBox::BanSecs,
            L("Ban for", "Блокировать на"),
            super::super::comes_to(s.ban_secs, 1).unwrap_or_default(),
            "3600",
            Look::Num(L("s", "с")),
            Some(s.max_auth_fail > 0),
            s,
            p,
            window,
            cx,
        );
        let timeout = self.form_field(
            WebBox::Timeout,
            L("Session timeout", "Время сеанса"),
            {
                let rule = L(
                    "An idle session ends after this. 0: never.",
                    "Неактивный сеанс завершится через это время. 0: никогда",
                );
                let much = super::super::comes_to(s.session_timeout_secs, 1);
                much.map_or(rule.to_owned(), |m| format!("{m}{stop}{rule}", stop = crate::i18n::stop()))
            },
            "3600",
            Look::Num(L("s", "с")),
            None,
            s,
            p,
            window,
            cx,
        );
        let sessions = self.form_field(
            WebBox::Sessions,
            L("Sessions at most", "Сеансов не больше"),
            L(
                "The least recently used one ends first. 0: no limit.",
                "Первым завершается давно не использованный. 0: без предела",
            )
            .to_owned(),
            "15",
            Look::Num(""),
            None,
            s,
            p,
            window,
            cx,
        );
        ui::Group::new(L("Sign-in", "Вход"))
            .icon("key-round")
            .about(L(
                "Who signs in to the web UI and how",
                "Кто и как входит в веб-интерфейс",
            ))
            .row(user)
            .row(pass)
            .row(local)
            .rows([wl, wl_row, fails, ban, timeout, sessions])
    }

    /// What keeps other pages out of it, the headers, a proxy before it, another page instead of its own.
    pub(super) fn web_security(
        &mut self,
        view: &WebUiView,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        let s = &view.settings;
        let d = WebUiSettings::default();
        let click = self.web_switch(
            "set-web-click",
            |s| &mut s.clickjacking,
            s,
            L("Block framing by other sites", "Защита от встраивания в\u{a0}чужие сайты"),
            L(
                "Other sites can't show the Web UI in a frame.",
                "Другие сайты не смогут показать веб-интерфейс во фрейме",
            ),
            p,
            window,
            cx,
        )
        .help(Term::Clickjacking);
        let csrf = self.web_switch(
            "set-web-csrf",
            |s| &mut s.csrf,
            s,
            L(
                "Cross-site request protection (CSRF)",
                "Защита от межсайтовых запросов (CSRF)",
            ),
            L(
                "A page on another site can't send commands through your browser.",
                "Страница другого сайта не сможет отправлять команды через ваш браузер",
            ),
            p,
            window,
            cx,
        )
        .help(Term::Csrf);
        let secure = self.web_switch(
            "set-web-secure",
            |s| &mut s.secure_cookie,
            s,
            L("Secure cookie over HTTPS", "Защищённый cookie при HTTPS"),
            L(
                "The session cookie is never sent over plain HTTP.",
                "Cookie сеанса никогда не уходит по обычному HTTP",
            ),
            p,
            window,
            cx,
        );
        let host = self.web_switch(
            "set-web-host",
            |s| &mut s.host_validation,
            s,
            L("Check the Host header", "Проверять заголовок Host"),
            L(
                "Only this computer's address and the server domains below are answered.",
                "Ответ идёт только на адрес этого компьютера и на домены ниже",
            ),
            p,
            window,
            cx,
        )
        .help(Term::HostHeader);
        let domains = self.form_field(
            WebBox::Domains,
            L("Server domains", "Домены сервера"),
            L(
                "Separated by “;”, with * as a wildcard; the whole name must match.",
                "Через «;», звёздочка заменяет любые символы. Имя должно совпасть целиком",
            )
            .to_owned(),
            "*",
            Look::Text(240.),
            Some(s.host_validation),
            s,
            p,
            window,
            cx,
        );
        let headers_t = self.web_switch(
            "set-web-headers",
            |s| &mut s.custom_headers_enabled,
            s,
            L("Add HTTP headers", "Добавлять заголовки HTTP"),
            L("Sent with every answer.", "Отправляются с\u{a0}каждым ответом"),
            p,
            window,
            cx,
        );
        let headers_on = s.custom_headers_enabled;
        let headers_state = self.web_headers(&s.custom_headers, window, cx);
        let headers_focused = headers_state
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx);
        let headers = ui::Row::new("set-web-headers-list", L("Headers", "Заголовки"))
            .hint(L(
                "One Name: value a line. Saved when you leave the box.",
                "По «Имя: значение» в\u{a0}строке. Сохраняется, когда уходите из поля",
            ))
            .error(self.web.headers_error.clone())
            .keywords("http headers заголовки")
            .wide()
            .sub(headers_on)
            .control(
                ui::text_area(headers_focused, self.web.headers_error.is_some(), p).child(
                    Textarea::new(&headers_state)
                        .appearance(false)
                        .bordered(false)
                        .disabled(!headers_on)
                        .font_family(theme::font_mono())
                        .text(12., 18.)
                        .h(px(3. * f32::from(theme::fs(18.)) + 8.)),
                ),
            )
            .changed(
                s.custom_headers != d.custom_headers,
                cx.listener(|this, _, _, cx| this.save_web(cx, None, |s| s.custom_headers.clear())),
            );
        let proxy = self.web_switch(
            "set-web-proxy",
            |s| &mut s.reverse_proxy,
            s,
            L("Behind a reverse proxy", "За обратным прокси"),
            L(
                "The client's address is taken from X-Forwarded-For, but only from the proxies listed below.",
                "Адрес клиента берётся из X-Forwarded-For, но только от прокси из списка ниже",
            ),
            p,
            window,
            cx,
        )
        .keywords("reverse proxy nginx x-forwarded-for прокси")
        .help(Term::ReverseProxy);
        let proxies = self.form_field(
            WebBox::Proxies,
            L("Trusted proxies", "Доверенные прокси"),
            L(
                "Addresses or subnets, separated by commas.",
                "Адреса или подсети через запятую",
            )
            .to_owned(),
            "10.0.0.5",
            Look::Text(240.),
            Some(s.reverse_proxy),
            s,
            p,
            window,
            cx,
        );
        let alt = self
            .web_switch(
                "set-web-alt",
                |s| &mut s.alt_webui_enabled,
                s,
                L("Alternative Web UI", "Другой веб-интерфейс"),
                L(
                    "A folder with a qBittorrent web UI such as VueTorrent; it is served instead of BoltTorrent's own page.",
                    "Папка с\u{a0}веб-интерфейсом для qBittorrent, например VueTorrent; он открывается вместо страницы BoltTorrent",
                ),
                p,
                window,
                cx,
            )
            .keywords("vuetorrent alternative webui");
        let alt_open = s.alt_webui_enabled || self.web.opened == Some("set-web-alt");
        let alt_path = self
            .folder_row(
                "set-web-altpath",
                L("Folder", "Папка"),
                (!s.alt_webui_path.trim().is_empty()).then(|| s.alt_webui_path.clone()),
                L(
                    "The folder that holds public\\ (and private\\).",
                    "Папка, в\u{a0}которой лежит public\\ (и private\\)",
                ),
                None,
                Rc::new(|this, f, cx| {
                    // What a refused switch asked for may be here now.
                    this.web.refused = None;
                    this.save_web(cx, None, move |s| s.alt_webui_path = f.unwrap_or_default())
                }),
                p,
                cx,
            )
            .sub(alt_open);
        ui::Group::new(L("Security", "Безопасность"))
            .icon("shield-half")
            .about(L(
                "Guards the web UI against other pages and requests. Usually left alone",
                "Защита веб-интерфейса от чужих страниц и запросов. Обычно не трогают",
            ))
            .rows([
                    click, csrf, secure, host, domains, headers_t, headers, proxy, proxies, alt,
                    alt_path,
                ])
    }

    /// A name on the internet that follows the address of this computer.
    pub(super) fn web_dyndns(
        &mut self,
        view: &WebUiView,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        let s = &view.settings;
        let st = &view.status;
        let d = WebUiSettings::default();
        let air = self.air_on(cx);
        let dyn_on = s.dyndns_enabled;
        let dyn_t = self
            .web_switch(
                "set-web-dyn",
                |s| &mut s.dyndns_enabled,
                s,
                L("Update a dynamic DNS name", "Обновлять динамическое DNS-имя"),
                &ui::and_air(
                    air,
                    L(
                        "Every 30 minutes the public address is checked and sent when it changed.",
                        "Раз в\u{a0}30 минут проверяется внешний адрес и отправляется, если сменился",
                    ),
                    L("Never through the VPN's adapter.", "Никогда через адаптер VPN"),
                ),
                p,
                window,
                cx,
            )
            .keywords("dyndns no-ip ddns")
            .help(Term::DynDns);
        let services = vec!["DynDNS".to_owned(), "No-IP".to_owned()];
        let chosen_service = usize::from(s.dyndns_service == DynDnsService::NoIp);
        let pick_service: OnPick<Self> = Rc::new(|this: &mut Self, i, _, cx| {
            let svc = if i == 1 {
                DynDnsService::NoIp
            } else {
                DynDnsService::DynDns
            };
            this.save_web(cx, None, move |s| s.dyndns_service = svc);
        });
        let dyn_open = self.menus.open == Some("set-web-dynsvc");
        let service_list = select(
            "set-web-dynsvc",
            &services,
            chosen_service,
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            pick_service,
            dyn_open,
        );
        let mut service = ui::Row::new("set-web-dynsvc-row", L("Service", "Сервис"))
            .keywords("dyndns no-ip")
            .sub(dyn_on)
            .control(service_list)
            .changed(
                s.dyndns_service != d.dyndns_service,
                cx.listener(move |this, _, _, cx| {
                    this.save_web(cx, None, move |s| {
                        s.dyndns_service = DynDnsService::default()
                    })
                }),
            );
        service = if let Some(e) = &st.dyndns_error {
            service
                .hint(L("Where the name is kept.", "Где хранится имя"))
                .error(Some(Lf!("Last update failed: {e}", "Последнее обновление не удалось: {e}")))
        } else if let Some(ip) = &st.dyndns_ip {
            service.hint(Lf!("Points to {ip}.", "Указывает на {ip}."))
        } else {
            service.hint(L(
                "Updates while the Web UI is on.",
                "Обновляется, пока веб-интерфейс включён.",
            ))
        };
        let dyn_domain = self.form_field(
            WebBox::DynDomain,
            L("Domain name", "Доменное имя"),
            String::new(),
            "changeme.dyndns.org",
            Look::Text(240.),
            Some(dyn_on),
            s,
            p,
            window,
            cx,
        );
        let dyn_user = self.form_field(
            WebBox::DynUser,
            L("User name at the service", "Имя у\u{a0}сервиса"),
            String::new(),
            "",
            Look::Text(180.),
            Some(dyn_on),
            s,
            p,
            window,
            cx,
        );
        let dyn_pass = self.form_field(
            WebBox::DynPass,
            L("Password at the service", "Пароль у\u{a0}сервиса"),
            if view.has_dyndns_password {
                L(
                    "Set. Kept encrypted for your Windows user; type a new one to change it.",
                    "Задан. Хранится зашифрованным для вашей учётной записи Windows; введите новый, чтобы сменить",
                )
                .to_owned()
            } else {
                L(
                    "The service needs it as it is, so it is kept, encrypted for your Windows user.",
                    "Сервису он нужен как есть, поэтому хранится зашифрованным для вашей учётной записи Windows",
                )
                .to_owned()
            },
            if view.has_dyndns_password { "••••••" } else { "" },
            Look::Text(180.),
            Some(dyn_on),
            s,
            p,
            window,
            cx,
        );
        ui::Group::new(L("Dynamic DNS", "Динамический DNS"))
            .icon("at-sign")
            .about(L(
                "A name that stays when your home IP changes",
                "Постоянное имя для меняющегося домашнего IP",
            ))
            .row(dyn_t)
            .rows([service, dyn_domain, dyn_user, dyn_pass])
    }
}

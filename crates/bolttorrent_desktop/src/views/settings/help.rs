//! «Справка рядом» (round 12): what the jargon of Settings means, in plain words.
//!
//! A row whose title holds a term people may not know gets a «?» after its title
//! (`ui::Row::help(Term::Dht)`); a press (or Enter / Space on it) opens a small card under it
//! with the term's [`Help`]: what it is, an example and when to change it. The rest of the row's
//! hint, which the row no longer shows (a row with help shows the first sentence only), closes
//! the card. Russian follows the sasha rules; [`nb`] puts in the no-break spaces when drawn.

use crate::i18n::L;

/// A term of Settings that gets a «?» and an explanation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Term {
    Peer,
    Seed,
    Piece,
    Availability,
    Slot,
    Requests,
    Slow,
    Rotation,
    Ratio,
    Miles,
    SeedTime,
    SuperSeed,
    Tracker,
    Tiers,
    Announce,
    AnnounceAddr,
    Dht,
    Pex,
    DhtNodes,
    Lsd,
    Utp,
    LanPeers,
    Overhead,
    Port,
    Upnp,
    Encryption,
    Adapter,
    Networks,
    Reach,
    Anonymous,
    Proxy,
    SystemProxy,
    Blocklist,
    Cidr,
    Prealloc,
    QbExt,
    Watch,
    Torznab,
    Jackett,
    ApiKey,
    Plugins,
    RssRules,
    Repack,
    EpisodeFilter,
    WebUi,
    HttpApi,
    Https,
    DynDns,
    Csrf,
    Clickjacking,
    HostHeader,
    ReverseProxy,
    Magnet,
    Metadata,
    Tmm,
    Layout,
    Masks,
    Motw,
    I2p,
    Sam,
    Tunnels,
    I2pMixed,
    Smtp,
    Tls,
    Quiet,
    Recheck,
    EmbeddedTracker,
    GeoIp,
    Mica,
}

/// One explanation: a heading, what it is, and when they apply an example and when to change it.
pub struct Help {
    pub title: &'static str,
    pub what: &'static str,
    pub example: Option<&'static str>,
    pub when: Option<&'static str>,
}

fn h(
    title: &'static str,
    what: &'static str,
    example: Option<&'static str>,
    when: Option<&'static str>,
) -> Help {
    Help {
        title,
        what,
        example,
        when,
    }
}

/// Russian typography for text written with plain spaces: a no-break space before « — » and
/// after the one-letter prepositions (в к с у о), so they never end a line.
pub fn nb(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c == ' ' {
            let next_dash = chars.get(i + 1) == Some(&'—');
            let prev = if i > 0 { Some(chars[i - 1]) } else { None };
            let before_prev = if i > 1 { Some(chars[i - 2]) } else { None };
            let one_letter = prev.is_some_and(|p| "вксуоВКСУО".contains(p))
                && before_prev.is_none_or(|b| !b.is_alphanumeric());
            if next_dash || one_letter {
                out.push('\u{a0}');
                continue;
            }
        }
        out.push(c);
    }
    out
}

/// The first sentence of a hint and the rest (None when it is one sentence). A sentence ends
/// with . ! or ? before a space and a capital, a digit, « or ∞; the first loses its full stop.
pub fn split_first(hint: &str) -> (String, Option<String>) {
    let chars: Vec<(usize, char)> = hint.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        if !matches!(c, '.' | '!' | '?') {
            continue;
        }
        let Some(&(_, sp)) = chars.get(k + 1) else { break };
        if !sp.is_whitespace() {
            continue;
        }
        let Some(&(j, nx)) = chars.get(k + 2) else { break };
        if nx.is_uppercase() || nx.is_ascii_digit() || matches!(nx, '«' | '"' | '“' | '∞') {
            let first = if c == '.' { &hint[..i] } else { &hint[..i + c.len_utf8()] };
            return (first.to_owned(), Some(hint[j..].to_owned()));
        }
    }
    (hint.to_owned(), None)
}

/// What `t` means beside a word of the window (`views::explain`): nothing is changed there, so
/// without «when to change it», and without the examples that speak of a setting.
pub fn in_window(t: Term) -> Help {
    let full = help(t);
    Help {
        example: full.example.filter(|_| !matches!(t, Term::Peer | Term::Ratio)),
        when: None,
        ..full
    }
}

/// What `t` means.
pub fn help(t: Term) -> Help {
    use Term::*;
    match t {
        Peer => h(
            L("What a peer is", "Что такое пир"),
            L(
                "A peer is another computer downloading or seeding the same torrent. Each peer takes one connection.",
                "Пир — другой компьютер, который качает или раздаёт ту же раздачу. На каждого пира уходит одно соединение.",
            ),
            Some(L(
                "Peers in all: 200. BoltTorrent then keeps no more than 200 connections at once.",
                "Пиров всего — 200: больше двухсот соединений сразу BoltTorrent не держит.",
            )),
            Some(L(
                "If the home internet slows down or the router restarts during downloads, lower it, to 200 for example.",
                "Если во время загрузок дома тормозит интернет или перезагружается роутер, уменьшите, например до 200.",
            )),
        ),
        Slot => h(
            L("Upload slots", "Сколько пиров получают отдачу"),
            L(
                "How many peers get data from you right now. The others stay connected but wait their turn (they are “choked”); BoltTorrent changes who gets it every few seconds.",
                "Сколько пиров получают от вас данные прямо сейчас. Остальные подключены, но ждут своей очереди (им «перекрыта» отдача); BoltTorrent меняет очередь каждые несколько секунд.",
            ),
            None,
            Some(L(
                "Usually left alone. Lower it if your upload is spread over so many peers that none of them gets a useful speed.",
                "Обычно не трогают. Уменьшают, если отдача делится на столько пиров, что никому не хватает скорости.",
            )),
        ),
        Requests => h(
            L("Requests from a peer", "Запросы пира"),
            L(
                "A peer asks for data in blocks of 16 KB and can order many at once. The limit stops a peer that asks for too much at a time.",
                "Пир просит данные кусками по 16 КБ и может заказать сразу много. Предел не даёт одному пиру заказать слишком много за раз.",
            ),
            None,
            Some(L("Usually left alone.", "Обычно не трогают.")),
        ),
        Slow => h(
            L("Slow torrents", "Медленные раздачи"),
            L(
                "A torrent that barely moves gives up its place in the queue: the next one starts, and the slow one carries on in the background.",
                "Раздача, которая еле идёт, уступает место в очереди: начинает качаться следующая, а медленная продолжает потихоньку.",
            ),
            Some(L(
                "Downloads at once: 3. One of them is stuck at 1 KB/s, so a fourth one starts.",
                "Качать одновременно — 3. Одна из трёх застряла на 1 КБ/с, и начинает качаться четвёртая.",
            )),
            None,
        ),
        Rotation => h(
            L("Rarest downloads first", "Сначала самые редкие"),
            L(
                "BoltTorrent asks the trackers how many seeds each finished download has and how many peers want it. Those short of seeds go first. One that uploads nothing for half an hour makes room. Downloads without an answer take turns in a quarter of the places.",
                "BoltTorrent спрашивает у трекеров, сколько сидов и желающих у каждой готовой загрузки. Первыми идут те, где сидов не хватает. Кто полчаса ничего не отдал, уступает место. Те, о ком трекеры молчат, по очереди занимают четверть мест.",
            ),
            Some(L(
                "Seed at once: 5. Out of 300 finished downloads, the five that almost nobody else seeds are running.",
                "Раздавать одновременно — 5. Из 300 готовых загрузок идут те пять, которые, кроме вас, почти никто не раздаёт.",
            )),
            Some(L(
                "Turn it on if you keep more finished downloads than you seed at once.",
                "Включите, если готовых загрузок у вас больше, чем раздаётся сразу.",
            )),
        ),
        Seed => h(
            L("What a seed is", "Что такое сид"),
            L(
                "A seed is a peer that has the whole torrent and only uploads it. The more seeds, the faster and the surer the download.",
                "Сид — пир, у которого раздача есть целиком: он только отдаёт. Чем больше сидов, тем быстрее и надёжнее загрузка.",
            ),
            None,
            None,
        ),
        Piece => h(
            L("What pieces are", "Что такое куски"),
            L(
                "A torrent is cut into pieces of one size. Each is checked on its own, so they come from different peers and in any order.",
                "Раздача поделена на куски одного размера. Каждый проверяется отдельно, поэтому они приходят от разных пиров и в любом порядке.",
            ),
            None,
            None,
        ),
        Availability => h(
            L("What availability is", "Что такое доступность"),
            L(
                "How many full copies of the torrent the peers you are connected to hold between them.",
                "Сколько полных копий раздачи набирается у всех пиров, с которыми вы сейчас соединены.",
            ),
            Some(L(
                "3.40 is three full copies and 40% of a fourth. Below 1.00 nobody connected has some of the pieces, and the download may stop short.",
                "3,40 — три полные копии и ещё 40 % четвёртой. Меньше 1,00 — каких-то кусков ни у кого из них нет, и загрузка может остановиться.",
            )),
            None,
        ),
        Ratio => h(
            L("What the ratio is", "Что такое рейтинг"),
            L(
                "How much you uploaded compared with the torrent's size. 1.0× means you gave back as much as you downloaded.",
                "Сколько вы отдали относительно размера раздачи. 1,0× — отдали столько же, сколько скачали.",
            ),
            Some(L(
                "A 4 GB torrent at 1.5× uploads 6 GB and then stops.",
                "Раздача на 4 ГБ при 1,5× отдаст 6 ГБ и остановится.",
            )),
            Some(L(
                "Private trackers often ask you to keep it at 1.0× or more.",
                "Закрытые трекеры часто требуют держать рейтинг не ниже 1,0×.",
            )),
        ),
        Miles => h(
            L("Copies and milestones", "Копии и вехи"),
            L(
                "How many times the whole torrent has gone out; other programs call it the ratio. The torrent grows with its copies: a Sprout at 1×, a Tree at 10×, a Grove at 100×, a Forest at 1000×, a Taiga at 10,000×. The milestones never end.",
                "Сколько раз раздача ушла целиком; в других программах это рейтинг. С копиями она растёт: на 1× Росток, на 10× Дерево, на 100× Роща, на 1000× Лес, на 10\u{a0}000× Тайга. Вехи не кончаются.",
            ),
            None,
            None,
        ),
        SeedTime => h(
            L("Seeding time", "Время раздачи"),
            L(
                "How long a finished download goes on seeding before it stops.",
                "Сколько времени готовая загрузка продолжает раздавать, прежде чем остановиться.",
            ),
            Some(L("1440 minutes is a day.", "1440 минут — сутки.")),
            Some(L(
                "Some private trackers ask you to seed for at least a set time.",
                "Некоторые закрытые трекеры требуют раздавать не меньше заданного времени.",
            )),
        ),
        SuperSeed => h(
            L("Super seeding", "Суперсид"),
            L(
                "A mode for a new torrent of which you are the only source: each peer gets a different piece, so the peers start trading with each other sooner.",
                "Режим для новой раздачи, у которой вы единственный источник: каждый пир получает свой кусочек, и пиры раньше начинают меняться между собой.",
            ),
            None,
            Some(L(
                "Only when you first share files of your own. Anywhere else it slows uploading down.",
                "Только когда вы впервые раздаёте свои файлы. В остальных случаях он замедляет отдачу.",
            )),
        ),
        Tracker => h(
            L("What a tracker is", "Что такое трекер"),
            L(
                "A server that knows who has a torrent and introduces peers to each other. The files themselves never go through it.",
                "Сервер, который знает, у кого есть раздача, и знакомит пиров друг с другом. Сами файлы через него не идут.",
            ),
            None,
            Some(L(
                "Add trackers of your own when torrents find few peers.",
                "Свои трекеры добавляют, когда у раздач мало пиров.",
            )),
        ),
        Tiers => h(
            L("Tracker groups", "Группы трекеров"),
            L(
                "A torrent's trackers come in groups (tiers). Usually a client asks them in turn until one answers, and the next group only when the whole group before it is silent.",
                "Трекеры раздачи собраны в группы. Обычно клиент спрашивает их по очереди, пока кто-то не ответит, а следующую группу — только если вся предыдущая молчит.",
            ),
            None,
            Some(L(
                "Turn on when trackers are often silent and peers are few. Trackers then get more requests.",
                "Включают, если трекеры часто молчат и пиров мало. Запросов к трекерам станет больше.",
            )),
        ),
        Announce => h(
            L("Talking to trackers", "Обращение к трекеру"),
            L(
                "Every few minutes a download tells its trackers “I am here, this is my port, this much is done” (an announce), and they answer with a list of peers.",
                "Раз в несколько минут загрузка сообщает трекерам: «я здесь, вот мой порт, скачано столько-то» (это анонс), а они отвечают списком пиров.",
            ),
            None,
            Some(L("Usually left alone.", "Обычно не трогают.")),
        ),
        AnnounceAddr => h(
            L("The address trackers see", "Адрес для трекеров"),
            L(
                "What downloads tell trackers instead of the address the tracker sees itself. Peers then try to reach you there.",
                "Что загрузки сообщают трекерам вместо адреса, который трекер видит сам. Пиры будут стучаться к вам по нему.",
            ),
            None,
            Some(L(
                "Only behind a proxy or an unusual router, when you know your outside address. Empty is right for almost everyone.",
                "Только за прокси или необычным роутером, когда вы точно знаете свой внешний адрес. Почти всем подходит пустое поле.",
            )),
        ),
        Dht => h(
            L("What DHT is", "Что такое DHT"),
            L(
                "The torrent network's shared “phone book”: peers find each other without a tracker. Magnet links rely on it too.",
                "Общая «телефонная книга» торрент-сети: пиры находят друг друга без трекера. На ней же работают magnet-ссылки.",
            ),
            None,
            Some(L(
                "Usually on. Private torrents never use it, even when it is on.",
                "Обычно включено. Закрытые раздачи DHT не используют, даже когда он включён.",
            )),
        ),
        Pex => h(
            L("Peer exchange (PEX)", "Обмен пирами (PEX)"),
            L(
                "Connected peers tell each other about the other peers of the same torrent, so more peers turn up without a tracker.",
                "Подключённые пиры рассказывают друг другу о других пирах той же раздачи, и пиров становится больше без трекера.",
            ),
            None,
            Some(L("Usually on.", "Обычно включено.")),
        ),
        DhtNodes => h(
            L("First DHT nodes", "Начальные узлы DHT"),
            L(
                "Addresses BoltTorrent first asks when it joins DHT with nothing remembered yet. After that it keeps nodes of its own.",
                "Адреса, к которым BoltTorrent обращается, когда входит в DHT впервые и ещё ничего не помнит. Дальше он хранит узлы сам.",
            ),
            None,
            Some(L(
                "Only when the built-in ones can't be reached, such as on a closed network. Empty: the built-in ones.",
                "Только если встроенные адреса недоступны, например в закрытой сети. Пусто — встроенные.",
            )),
        ),
        Lsd => h(
            L("Peers on your network (LSD)", "Пиры в домашней сети (LSD)"),
            L(
                "Finds computers on your own network with the same torrent. Data between you then moves at home-network speed, not over the internet.",
                "Находит компьютеры в вашей сети с той же раздачей. Обмен с ними идёт на скорости домашней сети, а не через интернет.",
            ),
            None,
            Some(L(
                "Usually on. Turn it off on a network that isn't yours, at work or in a café.",
                "Обычно включено. Выключают в чужой сети: на работе или в кафе.",
            )),
        ),
        Utp => h(
            L("What uTP is", "Что такое uTP"),
            L(
                "Connections over UDP in addition to ordinary TCP ones. Peers that don't take TCP connect this way, and it gets in the way of other programs less.",
                "Соединения по UDP вдобавок к обычным TCP. Так подключаются пиры, которые не принимают TCP, а сама передача меньше мешает другим программам.",
            ),
            None,
            Some(L("Usually on.", "Обычно включено.")),
        ),
        LanPeers => h(
            L("Peers on your home network", "Пиры в домашней сети"),
            L(
                "Computers on the same network as you. Data to and from them doesn't use your internet connection.",
                "Компьютеры в той же сети, что и вы. Обмен с ними не тратит интернет.",
            ),
            None,
            Some(L(
                "Turn off so your home network runs at full speed and the limits apply to the internet only.",
                "Выключите, чтобы домашняя сеть работала на полной скорости, а пределы касались только интернета.",
            )),
        ),
        Overhead => h(
            L("Protocol overhead", "Служебные данные"),
            L(
                "Besides the files, peers exchange messages of their own: who has what, which pieces are needed. That is a few per cent of the traffic.",
                "Кроме самих файлов, пиры обмениваются служебными сообщениями: у кого что есть, какие куски нужны. Это несколько процентов трафика.",
            ),
            None,
            Some(L(
                "Turn on when a limit must hold all the traffic, on a metered connection for example.",
                "Включите, если предел должен держать весь трафик, например на мобильном интернете.",
            )),
        ),
        Port => h(
            L("The port for incoming connections", "Порт для входящих"),
            L(
                "A port is the number of the “door” peers use to connect to you. A VPN with port forwarding gives you a number of its own.",
                "Порт — номер «двери», через которую пиры подключаются к вам. VPN с пробросом порта выдаёт свой номер.",
            ),
            None,
            Some(L(
                "When your VPN forwards a different port to you.",
                "Когда VPN выдал другой номер проброшенного порта.",
            )),
        ),
        Upnp => h(
            L("UPnP and NAT-PMP", "UPnP и NAT-PMP"),
            L(
                "A way to ask your home router to open a port without going into its settings. With an open port more peers can connect to you.",
                "Способ попросить домашний роутер открыть порт, не заходя в его настройки. С открытым портом к вам подключается больше пиров.",
            ),
            None,
            Some(L(
                "Turn off if UPnP is off on the router or you forwarded the port by hand.",
                "Выключите, если UPnP в роутере выключен или порт проброшен вручную.",
            )),
        ),
        Encryption => h(
            L("Encrypted connections", "Шифрование соединений"),
            L(
                "Keeps your provider from recognising torrent traffic and slowing it down. What you share is no secret: every peer sees it.",
                "Мешает провайдеру распознать торрент-трафик и замедлить его. Содержимое раздачи при этом не тайна: его видят все пиры.",
            ),
            None,
            Some(L(
                "“Encrypted only” when your provider throttles torrents. You will have fewer peers.",
                "«Только с шифрованием» — если провайдер режет торренты. Пиров станет меньше.",
            )),
        ),
        Adapter => h(
            L("Binding to the VPN adapter", "Привязка к адаптеру VPN"),
            L(
                "Air, the network for seeding through a VPN, sends and receives only through the VPN's network adapter. When the adapter goes, Air stops instead of going out directly: a kill switch.",
                "Эфир — сеть для раздачи через VPN. Он принимает и отдаёт только через сетевой адаптер VPN. Пропал адаптер — Эфир останавливается, а не выходит в интернет напрямую. Так работает «аварийный выключатель» (kill switch).",
            ),
            None,
            Some(L(
                "Pick the adapter your VPN made: it is marked “VPN” in the list. Not there? Turn the VPN on first.",
                "Выберите адаптер, который создал ваш VPN: в списке он помечен «VPN». Его нет — сначала включите VPN.",
            )),
        ),
        Networks => h(
            L("The regular network and Air", "Обычная сеть и Эфир"),
            L(
                "BoltTorrent runs two separate torrent sessions. One downloads and seeds through your ordinary network, as any torrent client. The other, Air, only seeds, and only through the VPN. So downloads go on when the VPN is off.",
                "BoltTorrent держит две отдельные торрент-сессии. Одна качает и раздаёт через обычную сеть, как любой торрент-клиент. Другая, Эфир, только раздаёт и только через VPN. Поэтому загрузки идут и без VPN.",
            ),
            None,
            None,
        ),
        Reach => h(
            L("Can peers reach you", "Достучатся ли пиры"),
            L(
                "To seed well, peers must be able to connect to you. That needs a port forwarded to this computer; behind a VPN, the VPN has to forward it.",
                "Чтобы хорошо раздавать, пиры должны подключаться к вам сами. Для этого порт должен быть проброшен на этот компьютер; за VPN его пробрасывает VPN.",
            ),
            None,
            None,
        ),
        Anonymous => h(
            L("Anonymous mode", "Анонимный режим"),
            L(
                "BoltTorrent stops telling peers and trackers which client it is and what your local address is.",
                "BoltTorrent перестаёт сообщать пирам и трекерам, какой у вас клиент и какой у вас адрес в домашней сети.",
            ),
            None,
            Some(L(
                "It does not hide your IP: for that you need a proxy or a VPN. Some private trackers refuse anonymous clients.",
                "Ваш IP он не прячет: для этого нужен прокси или VPN. Некоторые закрытые трекеры не пускают анонимные клиенты.",
            )),
        ),
        Proxy => h(
            L("SOCKS5 proxy", "Прокси SOCKS5"),
            L(
                "A server BoltTorrent connects through, so peers see its address instead of yours. socks5h:// also looks up names on the proxy, so your provider doesn't see which trackers you use.",
                "Сервер, через который подключается BoltTorrent: пиры видят его адрес вместо вашего. socks5h:// ещё и узнаёт адреса трекеров через прокси, и провайдер не видит, к каким трекерам вы ходите.",
            ),
            Some(L(
                "socks5h://127.0.0.1:9050 for Tor running on this computer.",
                "socks5h://127.0.0.1:9050 — для Tor на этом компьютере.",
            )),
            None,
        ),
        SystemProxy => h(
            L("System proxy", "Системный прокси"),
            L(
                "A proxy that the HTTP_PROXY and HTTPS_PROXY variables give every program of this computer, often set by a VPN client or developer tools. Like qBittorrent, BoltTorrent leaves it alone unless this is on.",
                "Прокси, который переменные HTTP_PROXY и HTTPS_PROXY задают всем программам этого компьютера; их часто ставят VPN-клиент или инструменты разработчика. Как и qBittorrent, BoltTorrent его не трогает, пока это не включено.",
            ),
            None,
            Some(L(
                "The peers never go through it: turned on, a download's trackers and its peers go different ways.",
                "Пиры через него не ходят никогда: с этим включённым трекеры загрузки и её пиры идут разными путями.",
            )),
        ),
        Blocklist => h(
            L("IP blocklist", "Чёрный список IP"),
            L(
                "A file of address ranges BoltTorrent never connects to: known spies of rights holders, broken clients. Lists come in eMule (.dat) and PeerGuardian (.p2p) formats. BoltTorrent reads the list again once a day.",
                "Файл с диапазонами адресов, с которыми BoltTorrent не соединяется: известные наблюдатели правообладателей, сломанные клиенты. Бывают в форматах eMule (.dat) и PeerGuardian (.p2p). BoltTorrent перечитывает список раз в\u{a0}день.",
            ),
            None,
            None,
        ),
        Cidr => h(
            L("An address or a range", "Адрес или диапазон"),
            L(
                "One address, such as 203.0.113.7, or a whole range written with a slash: 203.0.113.0/24 is every address from .0 to .255.",
                "Один адрес, например 203.0.113.7, или целый диапазон через косую черту: 203.0.113.0/24 — все адреса от .0 до .255.",
            ),
            None,
            None,
        ),
        Prealloc => h(
            L("Taking the space at once", "Место под файлы сразу"),
            L(
                "A file takes its whole size on the disk from the start: space can't run out halfway, and the file ends up in fewer pieces.",
                "Файл сразу занимает на диске весь свой размер: место не кончится посреди загрузки, а файл меньше дробится.",
            ),
            None,
            // #59: NTFS writes zeros up to the first piece that comes; `SetFileValidData` would skip it,
            // but needs an administrator and shows what was deleted from the disk before.
            Some(if cfg!(windows) {
                L(
                    "Hardly needed on an SSD; useful on a nearly full disk. On a hard disk a big file can pause at the start: it is first filled with zeros up to the piece that came. Switched off, it doesn't.",
                    "На SSD почти не нужно; на почти полном диске полезно. На жёстком диске большой файл поначалу может замирать: он сперва заполняется нулями до пришедшего куска. Если выключить, этого не будет.",
                )
            } else {
                L(
                    "Hardly needed on an SSD; useful on a nearly full disk.",
                    "На SSD почти не нужно; на почти полном диске — полезно.",
                )
            }),
        ),
        QbExt => h(
            L("The ending of unfinished files", "Окончание недокачанных файлов"),
            L(
                "A file has it until it is complete, so a player or an archiver doesn't open it by mistake. qBittorrent uses .!qB; you can type another one.",
                "Файл носит его, пока не докачан: плеер или архиватор не откроет его по ошибке. В qBittorrent это .!qB, а здесь можно вписать своё.",
            ),
            None,
            None,
        ),
        Watch => h(
            L("Watched folders", "Папки слежения"),
            L(
                "BoltTorrent looks into these folders and adds every .torrent file that appears there, as if you had opened it.",
                "BoltTorrent заглядывает в эти папки и добавляет каждый появившийся там файл .torrent, как будто вы открыли его сами.",
            ),
            Some(L(
                "A browser saves .torrent files to Downloads: watch that folder, and a click on a link starts the download.",
                "Браузер сохраняет .torrent в «Загрузки»: следите за этой папкой, и щелчок по ссылке сам начнёт загрузку.",
            )),
            None,
        ),
        Torznab => h(
            L("What Torznab is", "Что такое Torznab"),
            L(
                "A common way to search torrent sites. Programs such as Jackett and Prowlarr search many sites and answer BoltTorrent in Torznab.",
                "Общий способ искать по торрент-сайтам. Программы вроде Jackett и Prowlarr ищут по многим сайтам и отвечают BoltTorrent на этом языке.",
            ),
            None,
            None,
        ),
        Jackett => h(
            L("Jackett and Prowlarr", "Jackett и Prowlarr"),
            L(
                "Free programs that search dozens of torrent sites at once. Install one, add the sites in it, then copy the Torznab address of each site and the API key here.",
                "Бесплатные программы, которые ищут сразу по десяткам торрент-сайтов. Поставьте одну, добавьте в ней сайты и перенесите сюда адрес Torznab каждого сайта и API-ключ.",
            ),
            None,
            None,
        ),
        ApiKey => h(
            L("API key", "API-ключ"),
            L(
                "A password for programs: Jackett or Prowlarr answers only those who send it. Copy it from their page.",
                "Пароль для программ: Jackett или Prowlarr отвечает только тем, кто его прислал. Скопируйте его с их страницы.",
            ),
            None,
            None,
        ),
        Plugins => h(
            L("Search plugins", "Поисковые плагины"),
            L(
                "Small Python programs, the same as qBittorrent's, each of which searches one site. BoltTorrent runs them with the Python found on this computer.",
                "Небольшие программы на Python, те же, что у qBittorrent; каждая ищет по одному сайту. BoltTorrent запускает их через Python на этом компьютере.",
            ),
            None,
            None,
        ),
        RssRules => h(
            L("RSS rules", "Правила RSS"),
            L(
                "A feed lists new torrents of a site. A rule says which of them to download: by words in the name, by episode, into which folder.",
                "Лента перечисляет новые раздачи сайта. Правило говорит, какие из них качать: по словам в названии, по сериям, в какую папку.",
            ),
            Some(L(
                "A rule “Expanse 1080p” downloads every new episode of the series in that quality.",
                "Правило «Expanse 1080p» скачивает каждую новую серию в этом качестве.",
            )),
            None,
        ),
        Repack => h(
            L("REPACK and PROPER", "REPACK и PROPER"),
            L(
                "A corrected re-release of an episode that already came out. With this on, a rule downloads it even though that episode is already there.",
                "Исправленный повторный выпуск уже вышедшей серии. Если включено, правило скачает его, хотя эта серия уже есть.",
            ),
            None,
            None,
        ),
        EpisodeFilter => h(
            L("Smart episode filter", "Умный фильтр эпизодов"),
            L(
                "Reads the season and episode from a name (S02E05, 2x05) and downloads each episode once, whichever group released it.",
                "Узнаёт сезон и серию по названию (S02E05, 2x05) и качает каждую серию один раз, кто бы её ни выпустил.",
            ),
            None,
            None,
        ),
        WebUi => h(
            L("Web UI", "Веб-интерфейс"),
            L(
                "BoltTorrent answers like qBittorrent's web interface: open it in a browser, or connect programs made for qBittorrent (VueTorrent, Sonarr, Radarr, phone apps).",
                "BoltTorrent отвечает как веб-интерфейс qBittorrent: его можно открыть в браузере или подключить программы для qBittorrent (VueTorrent, Sonarr, Radarr, приложения для телефона).",
            ),
            None,
            Some(L(
                "Set a password before you open it to other computers.",
                "Задайте пароль, прежде чем открывать его другим компьютерам.",
            )),
        ),
        HttpApi => h(
            L("Local HTTP API", "Локальный HTTP API"),
            L(
                "A door for your own scripts on this computer: they can add torrents and read their state. Other computers can't use it.",
                "Дверь для ваших скриптов на этом компьютере: они могут добавлять раздачи и читать их состояние. С других компьютеров она недоступна.",
            ),
            None,
            None,
        ),
        Https => h(
            L("HTTPS and its certificate", "HTTPS и сертификат"),
            L(
                "HTTPS encrypts the connection to the web UI, so no one on the way reads your password. It needs a certificate and its key: files you get from Let's Encrypt or make yourself.",
                "HTTPS шифрует соединение с веб-интерфейсом, и пароль никто не подсмотрит по дороге. Нужны сертификат и ключ: файлы от Let's Encrypt или сделанные самостоятельно.",
            ),
            None,
            Some(L(
                "When the web UI is reached from outside your home network.",
                "Когда веб-интерфейс открыт за пределами домашней сети.",
            )),
        ),
        DynDns => h(
            L("Dynamic DNS", "Динамический DNS"),
            L(
                "Your provider may change your home IP. A DynDNS service gives you a fixed name, and BoltTorrent tells the service each new address.",
                "Провайдер может менять ваш домашний IP. Сервис DynDNS даёт постоянное имя, а BoltTorrent сообщает ему каждый новый адрес.",
            ),
            Some(L(
                "myseedbox.duckdns.org always leads to your computer.",
                "myseedbox.duckdns.org всегда ведёт на ваш компьютер.",
            )),
            None,
        ),
        Csrf => h(
            L("Cross-site requests (CSRF)", "Межсайтовые запросы (CSRF)"),
            L(
                "Stops a web page you visit from sending orders to the web UI in your name while you are signed in.",
                "Не даёт чужой странице, открытой в браузере, отдавать команды веб-интерфейсу от вашего имени, пока вы в него вошли.",
            ),
            None,
            Some(L(
                "Usually left on. Some old programs need it off.",
                "Обычно не выключают. Без неё обходятся только старые программы.",
            )),
        ),
        Clickjacking => h(
            L("Embedding in other sites", "Встраивание в чужие сайты"),
            L(
                "Stops another site from showing the web UI inside itself under a disguise and getting you to click its buttons (clickjacking).",
                "Не даёт чужому сайту показать веб-интерфейс внутри себя под видом чего-то другого и заставить вас нажать его кнопки (кликджекинг).",
            ),
            None,
            Some(L("Usually left on.", "Обычно не выключают.")),
        ),
        HostHeader => h(
            L("The Host header", "Заголовок Host"),
            L(
                "The web UI answers only to the names listed: a page that points its own name at your computer gets nothing.",
                "Веб-интерфейс отвечает только на перечисленные имена: страница, направившая своё имя на ваш компьютер, ничего не получит.",
            ),
            None,
            None,
        ),
        ReverseProxy => h(
            L("Reverse proxy", "Обратный прокси"),
            L(
                "A web server in front of BoltTorrent (nginx, Caddy) that takes requests from outside and passes them on. BoltTorrent then reads the visitor's real address from its headers.",
                "Веб-сервер перед BoltTorrent (nginx, Caddy), который принимает запросы снаружи и передаёт их дальше. Тогда настоящий адрес посетителя BoltTorrent берёт из его заголовков.",
            ),
            None,
            None,
        ),
        Magnet => h(
            L("Magnet links", "Magnet-ссылки"),
            L(
                "A link that holds only the torrent's fingerprint, no file. BoltTorrent finds the list of files through DHT and the peers.",
                "Ссылка, в которой только «отпечаток» раздачи, без файла. Список файлов BoltTorrent находит сам через DHT и пиров.",
            ),
            None,
            None,
        ),
        Metadata => h(
            L("Metadata", "Метаданные"),
            L(
                "The torrent's list of files and their sizes. A magnet link starts without it: until the metadata arrives, BoltTorrent doesn't know what is inside.",
                "Список файлов раздачи и их размеры. Magnet-ссылка начинается без него: пока метаданные не пришли, BoltTorrent не знает, что внутри.",
            ),
            Some(L(
                "Pausing when the metadata arrives lets you pick the files you need before anything downloads.",
                "Пауза после получения метаданных даёт выбрать нужные файлы, пока ничего не скачалось.",
            )),
            None,
        ),
        Tmm => h(
            L("Automatic and manual", "Автоматический и ручной"),
            L(
                "Automatic: a download lies in its category's folder and moves when it gets another category. What to do when the folder itself changes is chosen below. Manual: the files stay where they were put.",
                "Автоматический: загрузка лежит в папке своей категории и переезжает, когда категория меняется. Что делать, если сменилась сама папка, выбирается ниже. Ручной: файлы лежат там, куда их положили.",
            ),
            None,
            Some(L(
                "Automatic suits those who sort downloads by category.",
                "Автоматический подходит тем, кто раскладывает загрузки по категориям.",
            )),
        ),
        Layout => h(
            L("Content layout", "Раскладка файлов"),
            L(
                "Whether a torrent gets a folder of its own. Original: as the torrent says, usually a folder when there are several files. Create subfolder: always. Don't create: never.",
                "Получает ли раздача свою папку. «Как в торренте» — как задумал автор, обычно папка, если файлов несколько. «Создать подпапку» — всегда. «Без подпапки» — никогда.",
            ),
            None,
            None,
        ),
        Masks => h(
            L("Masks", "Маски имён"),
            L(
                "A mask is a pattern for a file name. * is any text, ? is one character.",
                "Маска — шаблон имени файла. * — любой текст, ? — один символ.",
            ),
            Some(L(
                "*.txt skips every text file; sample* skips everything that starts with sample.",
                "*.txt — все текстовые файлы; sample* — всё, что начинается на sample.",
            )),
            None,
        ),
        Motw => h(
            L("Mark of the Web", "Пометка «из интернета»"),
            L(
                "Windows remembers that a file came from the internet. Before opening it, Windows and Office warn you or open it read-only.",
                "Windows запоминает, что файл пришёл из интернета. Перед открытием Windows и Office предупредят или откроют его только для чтения.",
            ),
            None,
            None,
        ),
        I2p => h(
            L("What I2P is", "Что такое I2P"),
            L(
                "An anonymous network on top of the internet. Peers in it don't see your IP, but speeds there are lower.",
                "Анонимная сеть поверх интернета. Пиры в ней не видят ваш IP, но скорость там ниже.",
            ),
            None,
            Some(L(
                "It needs an I2P router (i2pd or Java I2P) running on this computer.",
                "Нужен свой маршрутизатор I2P (i2pd или Java I2P) на этом компьютере.",
            )),
        ),
        Sam => h(
            L("SAM", "SAM"),
            L(
                "The I2P router's door for programs. BoltTorrent connects to it to reach I2P; i2pd and Java I2P open it on port 7656.",
                "Дверь маршрутизатора I2P для программ. Через неё BoltTorrent выходит в I2P; i2pd и Java I2P открывают её на порту 7656.",
            ),
            None,
            Some(L(
                "Only when the router is on another computer or another port.",
                "Только если маршрутизатор на другом компьютере или порту.",
            )),
        ),
        Tunnels => h(
            L("I2P tunnels", "Туннели I2P"),
            L(
                "Traffic in I2P goes through chains of other people's routers. More tunnels: steadier and faster. Longer ones: more anonymous but slower.",
                "Трафик в I2P идёт по цепочкам чужих маршрутизаторов. Больше туннелей — стабильнее и быстрее; длиннее — анонимнее, но медленнее.",
            ),
            None,
            Some(L("Usually left alone.", "Обычно не трогают.")),
        ),
        I2pMixed => h(
            L("Mixed mode", "Смешанный режим"),
            L(
                "Torrents talk to I2P peers and to ordinary ones at the same time. Faster, but ordinary peers do see your IP.",
                "Раздачи общаются и с пирами I2P, и с обычными. Быстрее, но обычные пиры видят ваш IP.",
            ),
            None,
            None,
        ),
        Smtp => h(
            L("SMTP server", "SMTP-сервер"),
            L(
                "The server your mail service sends letters through. Its address is in the service's help.",
                "Сервер, через который почтовый сервис отправляет письма. Его адрес есть в справке сервиса.",
            ),
            Some(L(
                "smtp.gmail.com, smtp.yandex.ru, smtp.mail.ru.",
                "smtp.gmail.com, smtp.yandex.ru, smtp.mail.ru.",
            )),
            None,
        ),
        Tls => h(
            L("Secure connection", "Защищённое соединение"),
            L(
                "Encrypts the way to the mail server, so no one reads the password. SSL/TLS usually goes with port 465, STARTTLS with 587.",
                "Шифрует путь до почтового сервера, и пароль никто не подсмотрит. SSL/TLS обычно работает на порту 465, STARTTLS — на 587.",
            ),
            None,
            None,
        ),
        Quiet => h(
            L("Quiet mode", "Тихий режим"),
            L(
                "Spare speed limits you switch on with one press, so torrents don't get in the way of video calls or games. The other way back: full speed.",
                "Запасные пределы скорости, которые включаются одним нажатием, чтобы торренты не мешали звонкам и играм. Обратно — полная скорость.",
            ),
            None,
            None,
        ),
        Recheck => h(
            L("Checking files", "Перепроверка"),
            L(
                "BoltTorrent reads every file of the torrent again and compares it with the torrent's checksums. Damaged pieces are downloaded again.",
                "BoltTorrent заново читает все файлы раздачи и сверяет их с контрольными суммами торрента. Испорченные куски скачиваются заново.",
            ),
            None,
            Some(L(
                "Takes a long time on big torrents and keeps the disk busy.",
                "У больших раздач это долго и нагружает диск.",
            )),
        ),
        EmbeddedTracker => h(
            L("A tracker of your own", "Свой трекер"),
            L(
                "BoltTorrent can be a tracker itself: put its address into torrents you make, and peers find each other through your computer.",
                "BoltTorrent сам может быть трекером: укажите его адрес в своих торрентах, и пиры найдут друг друга через ваш компьютер.",
            ),
            None,
            Some(L(
                "For sharing within a home network or with friends.",
                "Для раздачи в домашней сети или друзьям.",
            )),
        ),
        GeoIp => h(
            L("Countries of peers", "Страны пиров"),
            L(
                "BoltTorrent looks up each peer's country by its IP in a free database (IP to Country Lite by DB-IP). Nothing is sent anywhere.",
                "BoltTorrent узнаёт страну пира по его IP в бесплатной базе (IP to Country Lite от DB-IP). Никуда ничего не отправляется.",
            ),
            None,
            None,
        ),
        Mica => h(
            L("Mica background", "Фон Mica"),
            L(
                "The Windows 11 material: the window's background takes a faint tint of the desktop picture behind it.",
                "Материал Windows 11: фон окна слегка окрашивается цветом картинки рабочего стола за ним.",
            ),
            None,
            None,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_split_after_the_first_sentence() {
        assert_eq!(
            split_first("Выключено: пиры с адресами вроде 192.168.x.x не ограничиваются. У раздачи через VPN иначе"),
            (
                "Выключено: пиры с адресами вроде 192.168.x.x не ограничиваются".to_owned(),
                Some("У раздачи через VPN иначе".to_owned())
            )
        );
        assert_eq!(split_first("Одно предложение"), ("Одно предложение".to_owned(), None));
        assert_eq!(split_first("Ratio 1.5× here."), ("Ratio 1.5× here.".to_owned(), None));
        assert_eq!(
            split_first("«A» does it. «B» does not."),
            ("«A» does it".to_owned(), Some("«B» does not.".to_owned()))
        );
    }

    #[test]
    fn no_break_spaces_go_where_the_rules_say() {
        assert_eq!(nb("Пусто — без предела"), "Пусто\u{a0}— без предела");
        assert_eq!(nb("в сети и с пирами"), "в\u{a0}сети и с\u{a0}пирами");
        // Not after a letter that ends a word.
        assert_eq!(nb("Загрузкой в сети"), "Загрузкой в\u{a0}сети");
        assert_eq!(nb("порт 6881"), "порт 6881");
    }

    #[test]
    fn every_term_has_both_languages() {
        let _g = crate::i18n::TEST_LOCK.lock();
        use Term::*;
        let all = [
            Peer, Seed, Piece, Availability, Slot, Requests, Slow, Rotation, Ratio, Miles, SeedTime, SuperSeed, Tracker, Tiers, Announce,
            AnnounceAddr, Dht, Pex, DhtNodes, Lsd, Utp, LanPeers, Overhead, Port, Upnp,
            Encryption, Adapter, Networks, Reach, Anonymous, Proxy, SystemProxy, Blocklist, Cidr,
            Prealloc, QbExt, Watch, Torznab, Jackett, ApiKey, Plugins, RssRules, Repack, EpisodeFilter,
            WebUi, HttpApi, Https, DynDns, Csrf, Clickjacking, HostHeader, ReverseProxy, Magnet,
            Metadata, Tmm, Layout, Masks, Motw, I2p, Sam, Tunnels, I2pMixed, Smtp, Tls, Quiet,
            Recheck, EmbeddedTracker, GeoIp, Mica,
        ];
        for lang in [crate::i18n::Lang::En, crate::i18n::Lang::Ru] {
            crate::i18n::set_lang(lang);
            for t in all {
                let x = help(t);
                assert!(!x.title.is_empty() && x.what.len() > 20, "{t:?}");
                // One line of a card is about 50 letters: the explanation stays short.
                assert!(x.what.chars().count() < 260, "{t:?} is long: {}", x.what);
            }
        }
        crate::i18n::set_lang(crate::i18n::Lang::En);
    }
}

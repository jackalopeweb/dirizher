use super::*;
use std::fs;
pub fn choose() -> Result<Role> {
    let base =
        PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LocalAppData")?).join("Dirizher");
    fs::create_dir_all(&base)?;
    let path = base.join("role.txt");
    let exe = std::env::current_exe()?;
    let legacy = exe
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let role = |s: &str| match s {
        "teacher" => Some(Role::Teacher),
        "student" => Some(Role::Student),
        _ => None,
    };
    if let Some(r) = role(&legacy)
        && (base.join(&legacy).join("profile-v1.dat").is_file()
            || std::env::args_os().nth(1).is_some_and(|s| s == "--updated"))
    {
        if !path.exists() {
            fs::write(&path, &legacy)?;
        }
        return Ok(r);
    }
    if let Some(r) = role(fs::read_to_string(&path).unwrap_or_default().trim()) {
        return Ok(r);
    }
    #[cfg(target_env = "gnu")]
    loader::prepare(&base)?;
    let events = EventLoopBuilder::<String>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Дирижёр")
        .with_decorations(false)
        .with_undecorated_shadow(true)
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_inner_size(LogicalSize::new(510., 330.))
        .with_resizable(false)
        .build(&events)?;
    let proxy = events.create_proxy();
    let mut context = WebContext::new(Some(base.join("picker")));
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(include_str!("../ui/choose.html"))
        .with_ipc_handler(move |req| {
            let _ = proxy.send_event(req.into_body());
        })
        .build(&window)?;
    events.run(move|event,_,control|{
        let _keep=(&window,&context);
        *control=ControlFlow::Wait;
        match event{
            Event::WindowEvent{event:WindowEvent::CloseRequested,..}=> *control=ControlFlow::Exit,
            Event::UserEvent(input)=>match input.as_str(){
                "drag"=>{let _=window.drag_window();}
                "close"=>*control=ControlFlow::Exit,
                "teacher"|"student"=>{
                    if fs::write(&path,&input).is_ok() && std::process::Command::new(&exe).spawn().is_ok(){
                        *control=ControlFlow::Exit;
                    }else{let _=view.evaluate_script("document.querySelector('output').textContent='Не удалось сохранить выбор'");}
                }
                _=>{}
            },
            _=>{}
        }
    })
}

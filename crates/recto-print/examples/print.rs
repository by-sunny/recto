use recto_document::Document;
use recto_print::{
    Control, Job, Orientation, OwnerWindow, PageRanges, Pages, Scaling, Settings, connect_printer,
    installed_printers, nearby_printers, print, print_with_system_dialog,
};
use std::error::Error;
use std::path::Path;
use std::time::{Duration, Instant};

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let words: Vec<_> = arguments.iter().map(String::as_str).collect();
    match words[..] {
        ["printers"] => list_printers(),
        ["times", printer, file] => measure(printer, file),
        ["dialog", file] => with_system_dialog(file),
        ["print", printer, file, ref options @ ..] => without_dialog(printer, file, options),
        _ => {
            println!("print printers");
            println!("print dialog FILE");
            println!("print times PRINTER FILE");
            println!(
                "print print PRINTER FILE [pages=1-3] [copies=2] [paper=A5] [scale=100] \
                 [orientation=landscape] [double-sided] [grayscale] [color] [without-annotations]"
            );
            Ok(())
        }
    }
}

fn list_printers() -> Result<(), Box<dyn Error>> {
    let control = Control::default();
    let start = Instant::now();
    let installed = installed_printers(&control)?;
    println!("installed printers in {:?}", start.elapsed());
    for printer in installed {
        let abilities = &printer.abilities;
        println!(
            "{} ({}), at {:?}, default {}, {:?}, color {}, grayscale {}, double-sided {}, copies {}",
            printer.name,
            printer.id,
            printer.location,
            printer.is_default,
            printer.state,
            abilities.color,
            abilities.choose_grayscale,
            abilities.double_sided,
            abilities.most_copies
        );
        for (index, paper) in abilities.papers.iter().enumerate() {
            let chosen = if index == abilities.default_paper {
                "*"
            } else {
                " "
            };
            println!(
                "  {chosen} {:?} loaded {} {:.1} x {:.1} {:?} {}",
                paper.name, paper.loaded, paper.width, paper.height, paper.margins, paper.id
            );
        }
    }
    let start = Instant::now();
    let nearby = nearby_printers(&control)?;
    println!("{} printers nearby in {:?}", nearby.len(), start.elapsed());
    Ok(())
}

fn measure(printer: &str, file: &str) -> Result<(), Box<dyn Error>> {
    let control = Control::default();
    let mut lists = Vec::new();
    let mut handovers = Vec::new();
    let job = job_for(file)?;
    for _ in 0..20 {
        let start = Instant::now();
        let printer = installed_printers(&control)?
            .into_iter()
            .find(|known| known.id == printer)
            .ok_or("no such printer")?;
        lists.push(start.elapsed());
        let settings = Settings::suited_to(&printer, &job);
        let start = Instant::now();
        print(&job, &printer, &settings, &control)?;
        handovers.push(start.elapsed());
    }
    for (name, mut times) in [("printers listed", lists), ("handed over", handovers)] {
        times.sort();
        println!(
            "{name}: median {:?}, slowest {:?}",
            times[times.len() / 2],
            times[times.len() - 1]
        );
    }
    Ok(())
}

fn job_for(file: &str) -> Result<Job, Box<dyn Error>> {
    let password = std::env::var("RECTO_PASSWORD").ok();
    let document = Document::open(Path::new(file), password.as_deref())?;
    let job = Job::new(document, file.rsplit('/').next().unwrap_or(file));
    Ok(Job {
        opened_with_password: password.is_some(),
        ..job
    })
}

fn with_system_dialog(file: &str) -> Result<(), Box<dyn Error>> {
    let outcome = print_with_system_dialog(
        &job_for(file)?,
        &OwnerWindow::default(),
        &Control::default(),
    )?;
    println!("{outcome:?}");
    Ok(())
}

fn without_dialog(printer: &str, file: &str, options: &[&str]) -> Result<(), Box<dyn Error>> {
    let mut job = job_for(file)?;
    let control = Control::default();
    let printer = installed_printers(&control)?
        .into_iter()
        .chain(nearby_printers(&control)?)
        .find(|known| known.id == printer)
        .ok_or("no such printer")?;
    let printer = connect_printer(&printer, &control)?.ok_or("cancelled")?;
    let mut settings = Settings::suited_to(&printer, &job);
    for option in options {
        match option.split_once('=') {
            Some(("pages", pages)) => {
                let ranges = PageRanges::parse(pages, job.document.page_count())?;
                settings.pages = Pages::Ranges(ranges);
            }
            Some(("copies", copies)) => settings.copies = copies.parse()?,
            Some(("scale", percent)) => settings.scaling = Scaling::Percent(percent.parse()?),
            Some(("orientation", "landscape")) => settings.orientation = Orientation::Landscape,
            Some(("orientation", "portrait")) => settings.orientation = Orientation::Portrait,
            Some(("paper", name)) => {
                settings.paper = printer
                    .abilities
                    .papers
                    .iter()
                    .find(|paper| paper.name.as_deref() == Some(name))
                    .cloned()
                    .ok_or("no such paper")?;
            }
            _ if *option == "double-sided" => settings.double_sided = true,
            _ if *option == "grayscale" => settings.grayscale = true,
            _ if *option == "color" => settings.grayscale = false,
            _ if *option == "without-annotations" => job.annotations = false,
            _ => return Err(format!("unknown option {option}").into()),
        }
    }
    let start = Instant::now();
    let outcome = print(&job, &printer, &settings, &control)?;
    println!("handed over in {:?}", start.elapsed());
    if let recto_print::Outcome::Sent(sent) = &outcome {
        sent.follow(Duration::from_secs(30))?;
        println!("finished after {:?}", start.elapsed());
    }
    Ok(())
}

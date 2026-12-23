import AppKit
import UniformTypeIdentifiers

let workspace = NSWorkspace.shared
print("default", workspace.urlForApplication(toOpen: UTType.pdf)?.path ?? "none")
for program in workspace.urlsForApplications(toOpen: UTType.pdf) {
    print("offered", program.path)
}

import SwiftUI

/// One list in execution order. The editor owns the live cursors.
struct TakeControls: View {
    @State var stage:Frequency
    @ObservedObject var owner:TakeEditor
    let run:()->Void
    let edit:(TakePass)->Void
    let settings:()->Void
    @State private var group = 1
    @State private var saved = false

    private func set(_ step:TakePass, remove:Bool = false) {
        owner.setPass(remove ? nil : step.rule,placement:step.placement,id:step.id,
                      groupSize:step.groupSize,deferRun:true)
        saved = false
    }

    private func candidate(_ rule:TakeRule,_ place:TakePlacement) -> TakePass {
        var step = TakePass(rule:rule,placement:place)
        step.rule.when = stage
        if stage == .paragraphs { step.paragraphCount = group }
        return step
    }

    private func row(_ step:TakePass) -> some View {
        HStack(spacing:5) {
            Text(step.rule.name).lineLimit(1).help(step.rule.system)
            Spacer()
            if step.rule.when == .paragraphs {
                Stepper("×\(step.groupSize)",value:SwiftUI.Binding(get:{step.groupSize},set:{ n in
                    var updated = step
                    updated.paragraphCount = n
                    set(updated)
                }),in:1...50).fixedSize()
            }
            if step.rule.when != .off && step.rule.when.destinations.count > 1 {
                Picker("Output",selection:SwiftUI.Binding(get:{step.placement},set:{ value in
                    var updated = step
                    updated.placement = value
                    set(updated)
                })) {
                    ForEach(step.rule.when.destinations,id:\.self) { Text($0.label).tag($0) }
                }.labelsHidden().frame(width:115)
            }
            Button { edit(step) } label: { Image(systemName:"pencil") }.help("Edit instruction")
            Button { set(step,remove:true) } label: { Image(systemName:"minus.circle") }.help("Remove instruction")
        }.controlSize(.small).frame(height:26)
    }

    var body:some View {
        VStack(alignment:.leading,spacing:10) {
            Text("Transformations").font(.headline)
            Picker("Add to stage",selection:$stage) {
                ForEach(Frequency.ordered.filter { $0 != .sentences },id:\.self) { Text($0.stage).tag($0) }
            }.labelsHidden().pickerStyle(.segmented)
            if stage == .paragraphs {
                Stepper("Every \(group) paragraph\(group == 1 ? "" : "s")",value:$group,in:1...50)
            }
            Text(hint).font(.callout).foregroundStyle(.secondary).fixedSize(horizontal:false,vertical:true)
            HStack {
                ForEach(stage.destinations,id:\.self) { place in
                    Menu(place.label) {
                        ForEach(TakePresets.rules,id:\.name) { rule in
                            Button(rule.name) { set(candidate(rule,place)) }
                                .disabled(owner.passes.contains { $0.placement == place && $0.rule.name == rule.name &&
                                    $0.rule.when == stage && (stage != .paragraphs || $0.groupSize == group) })
                        }
                        Divider()
                        Button("New instruction…") { edit(candidate(TakeRule(name:"",system:""),place)) }
                    }
                }
            }.controlSize(.small)
            Divider()
            ScrollView {
                VStack(alignment:.leading,spacing:4) {
                    if owner.passes.isEmpty { Text("Choose an instruction above to get started.").foregroundStyle(.secondary) }
                    ForEach(Frequency.ordered + [.off],id:\.self) { timing in
                        let steps = owner.passes.filter { $0.rule.when == timing }
                        if !steps.isEmpty {
                            Text(timing.stage).font(.caption.bold()).foregroundStyle(.secondary)
                            ForEach(steps) { step in row(step) }
                        }
                    }
                }.padding(.trailing,6).frame(maxWidth:.infinity,alignment:.leading)
            }
            Divider()
            HStack {
                Button(saved ? "Saved" : "Use for new dictations") {
                    TakePresets.use(owner.passes)
                    saved = true
                }.disabled(saved)
                Button("Settings…",action:settings)
                Spacer()
                if !owner.speechActive {
                    Button("Run",action:run).buttonStyle(.borderedProminent).disabled(owner.isBusy || owner.passes.isEmpty)
                }
            }.controlSize(.small).fixedSize(horizontal:false,vertical:true).layoutPriority(2)
        }.padding(14).frame(maxWidth:.infinity,maxHeight:.infinity)
    }

    private var hint:String {
        switch stage {
        case .chunks,.sentences: "Combine editing instructions in one pass as you speak. Original stays available."
        case .paragraphs: "Process cleaned paragraphs in groups. A long pause or a blank line marks a paragraph."
        case .sections: "Use Markdown headings to divide the document. The final section runs at finish."
        case .whole,.off: "New versions use the same processed transcript independently. Append and prepend keep the source intact."
        }
    }
}

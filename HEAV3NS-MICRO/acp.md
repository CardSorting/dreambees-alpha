EGG. We're tightening this into a **proof-gated integration**, not a speculative adapter exercise.

The key finding remains powerful: **Antigravity CLI and Grok Build both expose ACP over JSON-RPC stdio.** That gives us a credible shared protocol path. It does *not* prove their capabilities, lifecycle semantics, security behavior, or compatibility are identical. We will not pretend they are.

The architectural correction is this:

- **One ACP integration core** owns protocol correctness, process supervision, session lifecycle, event normalization, cancellation, and failure handling.
- **Two deliberately thin provider adapters** own only verified provider-specific launch, authentication prerequisites, version checks, and capability mapping.
- **HEAV3NS remains the authority** for orchestration, permissions, workspace boundaries, durable state, evidence, and final verification.
- **Unknown behavior becomes a blocking test or an explicit unsupported capability.** It does not become a guess, a silent fallback, or a permissive default.

The provider entry points are grounded in the discovered documentation: `agy acp` for Antigravity and `grok agent stdio` for Grok Build. Both use ACP's JSON-RPC stdio model.&#x20;

## **1. Connection and control-flow diagram**

This separates the control plane, protocol transport, provider processes, and state ownership. The important distinction: provider agents execute work, but they do not become the system of record or the policy authority.

\#chatgpt-mermaid-\_r_jf\_{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:16px;fill:rgb(237, 237, 237);}@keyframes edge-animation-frame{from{stroke-dashoffset:0;}}@keyframes dash{to{stroke-dashoffset:0;}}#chatgpt-mermaid-\_r_jf\_ .edge-animation-slow{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 50s linear infinite;stroke-linecap:round;}#chatgpt-mermaid-\_r_jf\_ .edge-animation-fast{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 20s linear infinite;stroke-linecap:round;}#chatgpt-mermaid-\_r_jf\_ .error-icon{fill:rgb(48, 48, 48);}#chatgpt-mermaid-\_r_jf\_ .error-text{fill:rgb(237, 237, 237);stroke:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jf\_ .edge-thickness-normal{stroke-width:1px;}#chatgpt-mermaid-\_r_jf\_ .edge-thickness-thick{stroke-width:3.5px;}#chatgpt-mermaid-\_r_jf\_ .edge-pattern-solid{stroke-dasharray:0;}#chatgpt-mermaid-\_r_jf\_ .edge-thickness-invisible{stroke-width:0;fill:none;}#chatgpt-mermaid-\_r_jf\_ .edge-pattern-dashed{stroke-dasharray:3;}#chatgpt-mermaid-\_r_jf\_ .edge-pattern-dotted{stroke-dasharray:2;}#chatgpt-mermaid-\_r_jf\_ .marker{fill:rgb(175, 175, 175);stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_jf\_ .marker.cross{stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_jf\_ svg{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:16px;}#chatgpt-mermaid-\_r_jf\_ p{margin:0;}#chatgpt-mermaid-\_r_jf\_ .label{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jf\_ .cluster-label text{fill:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jf\_ .cluster-label span{color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jf\_ .cluster-label span p{background-color:transparent;}#chatgpt-mermaid-\_r_jf\_ .label text,#chatgpt-mermaid-\_r_jf\_ span{fill:rgb(237, 237, 237);color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jf\_ .node rect,#chatgpt-mermaid-\_r_jf\_ .node circle,#chatgpt-mermaid-\_r_jf\_ .node ellipse,#chatgpt-mermaid-\_r_jf\_ .node polygon,#chatgpt-mermaid-\_r_jf\_ .node path{fill:rgb(9, 23, 44);stroke:rgb(31, 78, 148);stroke-width:1px;}#chatgpt-mermaid-\_r_jf\_ .rough-node .label text,#chatgpt-mermaid-\_r_jf\_ .node .label text,#chatgpt-mermaid-\_r_jf\_ .image-shape .label,#chatgpt-mermaid-\_r_jf\_ .icon-shape .label{text-anchor:middle;}#chatgpt-mermaid-\_r_jf\_ .node .katex path{fill:#000;stroke:#000;stroke-width:1px;}#chatgpt-mermaid-\_r_jf\_ .rough-node .label,#chatgpt-mermaid-\_r_jf\_ .node .label,#chatgpt-mermaid-\_r_jf\_ .image-shape .label,#chatgpt-mermaid-\_r_jf\_ .icon-shape .label{text-align:center;}#chatgpt-mermaid-\_r_jf\_ .node.clickable{cursor:pointer;}#chatgpt-mermaid-\_r_jf\_ .root .anchor path{fill:rgb(175, 175, 175)!important;stroke-width:0;stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_jf\_ .arrowheadPath{fill:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_jf\_ .edgePath .path{stroke:rgb(175, 175, 175);stroke-width:1px;}#chatgpt-mermaid-\_r_jf\_ .flowchart-link{stroke:rgb(175, 175, 175);fill:none;}#chatgpt-mermaid-\_r_jf\_ .edgeLabel{background-color:rgb(0, 0, 0);text-align:center;}#chatgpt-mermaid-\_r_jf\_ .edgeLabel p{background-color:rgb(0, 0, 0);}#chatgpt-mermaid-\_r_jf\_ .edgeLabel rect{opacity:0.5;background-color:rgb(0, 0, 0);fill:rgb(0, 0, 0);}#chatgpt-mermaid-\_r_jf\_ .labelBkg{background-color:rgba(0, 0, 0, 0.5);}#chatgpt-mermaid-\_r_jf\_ .cluster rect{fill:rgb(48, 48, 48);stroke:rgba(255, 255, 255, 0.15);stroke-width:1px;}#chatgpt-mermaid-\_r_jf\_ .cluster text{fill:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jf\_ .cluster span{color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jf\_ div.mermaidTooltip{position:absolute;text-align:center;max-width:200px;padding:2px;font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:12px;background:rgb(48, 48, 48);border:1px solid rgba(255, 255, 255, 0.15);border-radius:2px;pointer-events:none;z-index:100;}#chatgpt-mermaid-\_r_jf\_ .flowchartTitleText{text-anchor:middle;font-size:18px;fill:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jf\_ rect.text{fill:none;stroke-width:0;}#chatgpt-mermaid-\_r_jf\_ .icon-shape,#chatgpt-mermaid-\_r_jf\_ .image-shape{background-color:rgb(0, 0, 0);text-align:center;}#chatgpt-mermaid-\_r_jf\_ .icon-shape p,#chatgpt-mermaid-\_r_jf\_ .image-shape p{background-color:rgb(0, 0, 0);padding:2px;}#chatgpt-mermaid-\_r_jf\_ .icon-shape .label rect,#chatgpt-mermaid-\_r_jf\_ .image-shape .label rect{opacity:0.5;background-color:rgb(0, 0, 0);fill:rgb(0, 0, 0);}#chatgpt-mermaid-\_r_jf\_ .label-icon{display:inline-block;height:1em;overflow:visible;vertical-align:-0.125em;}#chatgpt-mermaid-\_r_jf\_ .node .label-icon path{fill:currentColor;stroke:revert;stroke-width:revert;}#chatgpt-mermaid-\_r_jf\_ .node .neo-node{stroke:rgb(31, 78, 148);}#chatgpt-mermaid-\_r_jf\_ [data-look="neo"].node rect,#chatgpt-mermaid-\_r_jf\_ [data-look="neo"].cluster rect,#chatgpt-mermaid-\_r_jf\_ [data-look="neo"].node polygon{stroke:url(#chatgpt-mermaid-\_r_jf\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_jf\_ [data-look="neo"].swimlane.cluster rect{filter:none;}#chatgpt-mermaid-\_r_jf\_ [data-look="neo"].node path{stroke:url(#chatgpt-mermaid-\_r_jf\_-gradient);stroke-width:1px;}#chatgpt-mermaid-\_r_jf\_ [data-look="neo"].node .outer-path{filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_jf\_ [data-look="neo"].node .neo-line path{stroke:rgb(31, 78, 148);filter:none;}#chatgpt-mermaid-\_r_jf\_ [data-look="neo"].node circle{stroke:url(#chatgpt-mermaid-\_r_jf\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_jf\_ [data-look="neo"].node circle .state-start{fill:#000000;}#chatgpt-mermaid-\_r_jf\_ [data-look="neo"].icon-shape .icon{fill:url(#chatgpt-mermaid-\_r_jf\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_jf\_ [data-look="neo"].icon-shape .icon-neo path{stroke:url(#chatgpt-mermaid-\_r_jf\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_jf\_ .node text{font-size:14px;font-weight:600;letter-spacing:normal;fill:rgb(232, 232, 232);}#chatgpt-mermaid-\_r_jf\_ .edgeLabels text{font-size:13px;font-weight:600;letter-spacing:-0.08px;fill:rgb(232, 232, 232);}#chatgpt-mermaid-\_r_jf\_ .node tspan[font-weight="normal"],#chatgpt-mermaid-\_r_jf\_ .edgeLabels tspan[font-weight="normal"]{font-weight:600;}#chatgpt-mermaid-\_r_jf\_ .edgeLabel .label rect{opacity:1;rx:13px;ry:13px;fill:rgb(19, 19, 19);stroke:rgb(47, 47, 47);stroke-width:1px;}#chatgpt-mermaid-\_r_jf\_ .node rect,#chatgpt-mermaid-\_r_jf\_ .node circle,#chatgpt-mermaid-\_r_jf\_ .node ellipse,#chatgpt-mermaid-\_r_jf\_ .node polygon,#chatgpt-mermaid-\_r_jf\_ .node path{fill:rgb(24, 24, 24);stroke:rgba(255, 255, 255, 0.1);stroke-width:1px;}#chatgpt-mermaid-\_r_jf\_ .node rect{rx:16px;ry:16px;}#chatgpt-mermaid-\_r_jf\_ .mermaid-decision .label-container{fill:rgb(19, 19, 19);stroke:rgb(47, 47, 47);stroke-dasharray:2,2;}#chatgpt-mermaid-\_r_jf\_ .edgePaths .flowchart-link{stroke:rgb(175, 175, 175);stroke-width:1px;stroke-linecap:round;stroke-linejoin:round;}#chatgpt-mermaid-\_r_jf\_ .marker{fill:rgb(175, 175, 175);stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_jf\_ :root{--mermaid-font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";}EXTERNAL PROVIDER PROCESSESPROVIDER ADAPTERS — THIN, EXPLICITSHARED ACP INTEGRATION COREHEAV3NS-CODE — AUTHORITATIVE CONTROL PLANEAntigravity AgentGrok Build AgentGoogle-managedAuthenticationxAI-managed AuthenticationAntigravity AdapterGrok Build Adapteragy acpgrok agent stdioProvider Process SupervisorACP Transport — JSON-RPCover stdioProtocol State MachineEvent / Result NormalizerCancellation & FailureControllerLUMI OrchestratorProvider Selection PolicyCapability & CompatibilityGateWorkspace / PermissionEnforcementSession ManagerBroccoliQueue — DurableJobsBroccoliDB — CanonicalStateEvidence, Audit & VerificationNormalized Event InterfaceApproved provider + verifiedcapabilitiesMissing / incompatiblecapabilityVerified launch configurationVerified launch configurationACP messages onlyACP messages onlyEnforced outside providerEnforced outside providerVerified outcome onlyJob outcome / retry decision

### **The actual execution pathway**

\#chatgpt-mermaid-\_r_jm\_{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:16px;fill:rgb(237, 237, 237);}@keyframes edge-animation-frame{from{stroke-dashoffset:0;}}@keyframes dash{to{stroke-dashoffset:0;}}#chatgpt-mermaid-\_r_jm\_ .edge-animation-slow{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 50s linear infinite;stroke-linecap:round;}#chatgpt-mermaid-\_r_jm\_ .edge-animation-fast{stroke-dasharray:9,5!important;stroke-dashoffset:900;animation:dash 20s linear infinite;stroke-linecap:round;}#chatgpt-mermaid-\_r_jm\_ .error-icon{fill:rgb(48, 48, 48);}#chatgpt-mermaid-\_r_jm\_ .error-text{fill:rgb(237, 237, 237);stroke:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jm\_ .edge-thickness-normal{stroke-width:1px;}#chatgpt-mermaid-\_r_jm\_ .edge-thickness-thick{stroke-width:3.5px;}#chatgpt-mermaid-\_r_jm\_ .edge-pattern-solid{stroke-dasharray:0;}#chatgpt-mermaid-\_r_jm\_ .edge-thickness-invisible{stroke-width:0;fill:none;}#chatgpt-mermaid-\_r_jm\_ .edge-pattern-dashed{stroke-dasharray:3;}#chatgpt-mermaid-\_r_jm\_ .edge-pattern-dotted{stroke-dasharray:2;}#chatgpt-mermaid-\_r_jm\_ .marker{fill:rgb(175, 175, 175);stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_jm\_ .marker.cross{stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_jm\_ svg{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:16px;}#chatgpt-mermaid-\_r_jm\_ p{margin:0;}#chatgpt-mermaid-\_r_jm\_ .label{font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jm\_ .cluster-label text{fill:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jm\_ .cluster-label span{color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jm\_ .cluster-label span p{background-color:transparent;}#chatgpt-mermaid-\_r_jm\_ .label text,#chatgpt-mermaid-\_r_jm\_ span{fill:rgb(237, 237, 237);color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jm\_ .node rect,#chatgpt-mermaid-\_r_jm\_ .node circle,#chatgpt-mermaid-\_r_jm\_ .node ellipse,#chatgpt-mermaid-\_r_jm\_ .node polygon,#chatgpt-mermaid-\_r_jm\_ .node path{fill:rgb(9, 23, 44);stroke:rgb(31, 78, 148);stroke-width:1px;}#chatgpt-mermaid-\_r_jm\_ .rough-node .label text,#chatgpt-mermaid-\_r_jm\_ .node .label text,#chatgpt-mermaid-\_r_jm\_ .image-shape .label,#chatgpt-mermaid-\_r_jm\_ .icon-shape .label{text-anchor:middle;}#chatgpt-mermaid-\_r_jm\_ .node .katex path{fill:#000;stroke:#000;stroke-width:1px;}#chatgpt-mermaid-\_r_jm\_ .rough-node .label,#chatgpt-mermaid-\_r_jm\_ .node .label,#chatgpt-mermaid-\_r_jm\_ .image-shape .label,#chatgpt-mermaid-\_r_jm\_ .icon-shape .label{text-align:center;}#chatgpt-mermaid-\_r_jm\_ .node.clickable{cursor:pointer;}#chatgpt-mermaid-\_r_jm\_ .root .anchor path{fill:rgb(175, 175, 175)!important;stroke-width:0;stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_jm\_ .arrowheadPath{fill:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_jm\_ .edgePath .path{stroke:rgb(175, 175, 175);stroke-width:1px;}#chatgpt-mermaid-\_r_jm\_ .flowchart-link{stroke:rgb(175, 175, 175);fill:none;}#chatgpt-mermaid-\_r_jm\_ .edgeLabel{background-color:rgb(0, 0, 0);text-align:center;}#chatgpt-mermaid-\_r_jm\_ .edgeLabel p{background-color:rgb(0, 0, 0);}#chatgpt-mermaid-\_r_jm\_ .edgeLabel rect{opacity:0.5;background-color:rgb(0, 0, 0);fill:rgb(0, 0, 0);}#chatgpt-mermaid-\_r_jm\_ .labelBkg{background-color:rgba(0, 0, 0, 0.5);}#chatgpt-mermaid-\_r_jm\_ .cluster rect{fill:rgb(48, 48, 48);stroke:rgba(255, 255, 255, 0.15);stroke-width:1px;}#chatgpt-mermaid-\_r_jm\_ .cluster text{fill:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jm\_ .cluster span{color:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jm\_ div.mermaidTooltip{position:absolute;text-align:center;max-width:200px;padding:2px;font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";font-size:12px;background:rgb(48, 48, 48);border:1px solid rgba(255, 255, 255, 0.15);border-radius:2px;pointer-events:none;z-index:100;}#chatgpt-mermaid-\_r_jm\_ .flowchartTitleText{text-anchor:middle;font-size:18px;fill:rgb(237, 237, 237);}#chatgpt-mermaid-\_r_jm\_ rect.text{fill:none;stroke-width:0;}#chatgpt-mermaid-\_r_jm\_ .icon-shape,#chatgpt-mermaid-\_r_jm\_ .image-shape{background-color:rgb(0, 0, 0);text-align:center;}#chatgpt-mermaid-\_r_jm\_ .icon-shape p,#chatgpt-mermaid-\_r_jm\_ .image-shape p{background-color:rgb(0, 0, 0);padding:2px;}#chatgpt-mermaid-\_r_jm\_ .icon-shape .label rect,#chatgpt-mermaid-\_r_jm\_ .image-shape .label rect{opacity:0.5;background-color:rgb(0, 0, 0);fill:rgb(0, 0, 0);}#chatgpt-mermaid-\_r_jm\_ .label-icon{display:inline-block;height:1em;overflow:visible;vertical-align:-0.125em;}#chatgpt-mermaid-\_r_jm\_ .node .label-icon path{fill:currentColor;stroke:revert;stroke-width:revert;}#chatgpt-mermaid-\_r_jm\_ .node .neo-node{stroke:rgb(31, 78, 148);}#chatgpt-mermaid-\_r_jm\_ [data-look="neo"].node rect,#chatgpt-mermaid-\_r_jm\_ [data-look="neo"].cluster rect,#chatgpt-mermaid-\_r_jm\_ [data-look="neo"].node polygon{stroke:url(#chatgpt-mermaid-\_r_jm\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_jm\_ [data-look="neo"].swimlane.cluster rect{filter:none;}#chatgpt-mermaid-\_r_jm\_ [data-look="neo"].node path{stroke:url(#chatgpt-mermaid-\_r_jm\_-gradient);stroke-width:1px;}#chatgpt-mermaid-\_r_jm\_ [data-look="neo"].node .outer-path{filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_jm\_ [data-look="neo"].node .neo-line path{stroke:rgb(31, 78, 148);filter:none;}#chatgpt-mermaid-\_r_jm\_ [data-look="neo"].node circle{stroke:url(#chatgpt-mermaid-\_r_jm\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_jm\_ [data-look="neo"].node circle .state-start{fill:#000000;}#chatgpt-mermaid-\_r_jm\_ [data-look="neo"].icon-shape .icon{fill:url(#chatgpt-mermaid-\_r_jm\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_jm\_ [data-look="neo"].icon-shape .icon-neo path{stroke:url(#chatgpt-mermaid-\_r_jm\_-gradient);filter:drop-shadow( 1px 2px 2px rgba(185,185,185,1));}#chatgpt-mermaid-\_r_jm\_ .node text{font-size:14px;font-weight:600;letter-spacing:normal;fill:rgb(232, 232, 232);}#chatgpt-mermaid-\_r_jm\_ .edgeLabels text{font-size:13px;font-weight:600;letter-spacing:-0.08px;fill:rgb(232, 232, 232);}#chatgpt-mermaid-\_r_jm\_ .node tspan[font-weight="normal"],#chatgpt-mermaid-\_r_jm\_ .edgeLabels tspan[font-weight="normal"]{font-weight:600;}#chatgpt-mermaid-\_r_jm\_ .edgeLabel .label rect{opacity:1;rx:13px;ry:13px;fill:rgb(19, 19, 19);stroke:rgb(47, 47, 47);stroke-width:1px;}#chatgpt-mermaid-\_r_jm\_ .node rect,#chatgpt-mermaid-\_r_jm\_ .node circle,#chatgpt-mermaid-\_r_jm\_ .node ellipse,#chatgpt-mermaid-\_r_jm\_ .node polygon,#chatgpt-mermaid-\_r_jm\_ .node path{fill:rgb(24, 24, 24);stroke:rgba(255, 255, 255, 0.1);stroke-width:1px;}#chatgpt-mermaid-\_r_jm\_ .node rect{rx:16px;ry:16px;}#chatgpt-mermaid-\_r_jm\_ .mermaid-decision .label-container{fill:rgb(19, 19, 19);stroke:rgb(47, 47, 47);stroke-dasharray:2,2;}#chatgpt-mermaid-\_r_jm\_ .edgePaths .flowchart-link{stroke:rgb(175, 175, 175);stroke-width:1px;stroke-linecap:round;stroke-linejoin:round;}#chatgpt-mermaid-\_r_jm\_ .marker{fill:rgb(175, 175, 175);stroke:rgb(175, 175, 175);}#chatgpt-mermaid-\_r_jm\_ :root{--mermaid-font-family:-apple-system-body,ui-sans-serif,-apple-system,system-ui,"Segoe UI",Helvetica,"Apple Color Emoji",Arial,sans-serif,"Segoe UI Emoji","Segoe UI Symbol";}LUMI receives a taskCreate durable job andHEAV3NS sessionResolve requested providerCheck binary identity,version, ACP availabilityProvider passes compatibilitygate?Reject provider for thisexecutionRecord reason and preservejob stateReturn explicit failure orrequest approved alternativeResolve provider-specificauth prerequisitesAuthentication valid?Stop before task dispatchReportauthentication-required stateCreate isolated workspaceand session contextStart supervised providerprocessInitialize ACP JSON-RPCconnectionProtocol initialization valid?Terminate process andrecord protocol failureNegotiate and validatecapabilitiesRequired capabilitiessupported?Mark capability unsupportedReject task or require explicitapproved re-planCreate or load providersessionDispatch task through ACPReceive and validate ACPmessagesEnforce permission andworkspace policyExecution continues?Validate terminal resultClassify failure and preserveevidenceConfirm cancellation andprocess terminationIndependent output andside-effect verificationRetry only if classified safeand idempotentClose session according toverified lifecycleVerification passes?Commit verified outcome tocanonical stateMark unverified / failed; donot claim successDurable retry decision inBroccoliQueueClose job with evidenceNoYesNoYesNoYesNoYesYesNo — completedNo — failedCancelledYesNo

The second diagram is the execution contract. A provider starting successfully is not a successful task. An ACP response is not proof that a requested side effect happened. An exit code is not proof of correct completion. **The job closes successfully only after HEAV3NS verifies the outcome.**

## **2. The stricter integration rules**

| Area         | Required guarantee                                                      | Failure behavior                    |
| ------------ | ----------------------------------------------------------------------- | ----------------------------------- |
| Protocol     | Valid ACP initialization, message framing, request/response correlation | Reject connection                   |
| Capabilities | Runtime-negotiated and validated against task requirements              | Reject unsupported task             |
| Process      | Supervised lifecycle, bounded output, explicit termination              | Kill/reap and record                |
| Sessions     | HEAV3NS session identity mapped to isolated provider session            | Reject ambiguous mapping            |
| State        | Canonical state remains in HEAV3NS/BroccoliDB                           | Never promote vendor cache to truth |
| Jobs         | Durable job state and explicit retry classification                     | No blind retry                      |
| Permissions  | Enforced outside the provider process                                   | Deny by default                     |
| Workspace    | Explicitly bounded read/write scope                                     | Reject out-of-scope operation       |
| Credentials  | Provider-managed authentication, never copied into task state           | Stop on auth failure                |
| Updates      | Version identity, compatibility validation, staged rollout and rollback | Keep last known-good version        |
| Results      | Independent verification of claimed outcome                             | Mark unverified, never success      |

A crucial point: **ACP is a communication protocol, not a sandbox.** HEAV3NS must enforce filesystem, process, network, and permission boundaries independently of what either provider claims to support.

Antigravity's headless documentation also describes soft-denied tool actions in some permission situations. That means a zero process exit code alone cannot be treated as a successful operation if a headless fallback is ever considered.&#x20;

## **3. Direct agent commission — source-grounded, proof-gated**

This is the instruction I would give the implementation agent. It deliberately prevents the agent from jumping straight into writing two adapters before proving what HEAV3NS already provides and what each provider actually supports.

# ACP Provider Integration — Commission 008

## Forensic Architecture Audit, Contract Proof, and Dual-Provider Implementation

**Priority:** Critical\
**Execution policy:** Evidence-first, fail-closed, no speculative implementation\
**Target providers:**

- Google Antigravity CLI: `agy acp`
- xAI Grok Build: `grok agent stdio`

**Architectural authority:** HEAV3NS-CODE / LUMI\
**Canonical persistence:** Existing HEAV3NS persistence architecture, including BroccoliDB and BroccoliQueue where verified in source.

---

## MISSION

Integrate Antigravity CLI and Grok Build into HEAV3NS-CODE through their native Agent Client Protocol (ACP) interfaces.

The objective is not to build two independent coding-agent integrations.

The objective is to establish one rigorously verified ACP integration core with two provider-specific adapters, without duplicating orchestration, session management, persistence, permission enforcement, or execution policy.

The integration must preserve HEAV3NS as the authoritative control plane.

Provider agents are execution backends. They are not authorities over HEAV3NS state, permissions, evidence, or task completion.

**No implementation may be justified by architectural intuition alone. Every implementation decision must trace to inspected source, authoritative provider documentation, a protocol specification, or an executable test.**

## PHASE 0 — SOURCE AND REPOSITORY IDENTITY

Before modifying anything:

1. Inspect the actual HEAV3NS-CODE repository and establish:
   - Repository identity and current branch.
   - Current commit SHA.
   - Working-tree status.
   - Relevant module structure.
   - Existing agent/provider/tool interfaces.
   - Existing process supervision and subprocess abstractions.
   - Existing session and workspace isolation mechanisms.
   - Existing event and streaming interfaces.
   - Existing cancellation and timeout behavior.
   - Existing persistence, job, and recovery mechanisms.
   - Existing permission and security boundaries.
   - Existing test and benchmark infrastructure.
2. Inspect the complete relevant source files, not just README descriptions.
3. Establish whether a provider abstraction or ACP implementation already exists.
4. Identify the smallest extension point that can support both providers.
5. Record existing contracts that must remain unchanged.
6. Record any architectural conflict before proposing a change.

**Blocking rule:** If the repository or required source files cannot be inspected, stop. Produce an access and evidence report. Do not fabricate interfaces, module paths, function names, or implementation details.

**Deliverable:** Repository Baseline and Existing Contract Inventory.

## PHASE 1 — PROVIDER FORENSICS

Inspect both provider implementations and their authoritative documentation independently.

### Antigravity

Verify:

- `agy acp` availability and exact launch behavior.
- ACP initialization and supported protocol version.
- Supported ACP methods and notifications.
- Session creation, loading, persistence, and termination behavior.
- Authentication prerequisites and credential ownership.
- Tool and permission behavior.
- Streaming and terminal-result semantics.
- Cancellation behavior.
- Error responses and process exit behavior.
- Supported configuration flags.
- Version identification and update behavior.
- Relevant terms, data handling, and commercial-use constraints.

Inspect the headless interface separately. Do not assume that ACP and headless modes have equivalent semantics.

### Grok Build

Verify:

- `grok agent stdio` availability and exact launch behavior.
- ACP initialization and supported protocol version.
- Supported ACP methods and notifications.
- Session creation, loading, persistence, and termination behavior.
- Authentication prerequisites and credential ownership.
- Tool and permission behavior.
- Streaming and terminal-result semantics.
- Cancellation behavior.
- Error responses and process exit behavior.
- Supported configuration flags.
- Version identification and update behavior.
- License and third-party dependency notices.

Inspect its source crates and relevant implementation rather than relying exclusively on its root README or generated manifest.

### Provider evidence matrix

For every capability, record:

| Field               | Required evidence                                        |
| ------------------- | -------------------------------------------------------- |
| Capability          | Exact method, notification, or behavior                  |
| Antigravity         | Verified / unsupported / unknown                         |
| Grok Build          | Verified / unsupported / unknown                         |
| Source              | Exact file, documentation section, or protocol reference |
| Test                | Reproducible test proving the behavior                   |
| Adapter consequence | Supported, explicitly rejected, or deferred              |

Do not convert `unknown` into `supported`.

Do not assume that two providers implement a capability identically because they both implement ACP.

**Deliverable:** Provider Capability and Behavioral Compatibility Matrix.

## PHASE 2 — CONTRACT DESIGN BEFORE IMPLEMENTATION

Only after Phases 0 and 1 are accepted:

Define the smallest shared ACP contract required by actual HEAV3NS usage.

The shared core must explicitly define:

1. Process startup and readiness.
2. ACP initialization and protocol negotiation.
3. JSON-RPC message framing and parsing.
4. Request IDs and response correlation.
5. Notifications and asynchronous events.
6. Session lifecycle.
7. Capability discovery and validation.
8. Task dispatch.
9. Permission requests and decisions.
10. Cancellation.
11. Error classification.
12. Process termination and cleanup.
13. Event normalization.
14. Resource limits and observability.
15. Independent result verification.

The design must distinguish:

- JSON-RPC protocol failure.
- ACP method failure.
- Provider execution failure.
- Permission denial.
- Authentication failure.
- Process crash.
- Timeout.
- Cancellation.
- Malformed or incomplete output.
- Successful execution with failed verification.

Do not collapse these states into a generic success/failure boolean.

Define explicit state transitions and legal transition conditions.

### Shared core versus adapters

The shared core owns protocol and lifecycle behavior.

The Antigravity adapter owns only verified Antigravity-specific configuration and behavior.

The Grok Build adapter owns only verified Grok-specific configuration and behavior.

Provider-specific behavior must not leak into the shared core as unexplained conditionals.

Conversely, do not build abstractions for hypothetical providers or capabilities that have not been demonstrated.

**Deliverable:** ACP Contract Specification, State Machine, and Architecture Decision Record.

## PHASE 3 — SECURITY AND ISOLATION PROOF

The integration must not treat ACP as a security boundary.

HEAV3NS must retain authority over:

- Filesystem access.
- Workspace selection.
- Process execution.
- Network access.
- Permission decisions.
- Resource consumption.
- Session ownership.
- Job state.
- Canonical history.
- Verification and completion.

Required controls:

1. Isolate provider processes and workspaces according to the existing HEAV3NS security architecture.
2. Keep provider credentials within provider-managed authentication mechanisms.
3. Never place credentials in prompts, logs, snapshots, provider-neutral event records, or canonical project state.
4. Do not share provider credential directories or account state.
5. Keep ACP stdout protocol-pure. Route diagnostics through a separately managed stderr channel.
6. Bound stdout, stderr, message sizes, event queues, and retained diagnostic output.
7. Define behavior for malformed messages, oversized messages, unexpected EOF, and process hangs.
8. Ensure cancellation reaches the provider and that process termination is independently confirmed.
9. Prevent one provider session from reading or modifying another provider's session artifacts.
10. Prevent provider-generated state from silently becoming HEAV3NS canonical state.

Do not introduce permissive execution flags as a shortcut.

Do not assume a provider's permission UI or policy is sufficient to enforce HEAV3NS policy.

**Deliverable:** Threat Model, Isolation Design, and Security Test Plan.

## PHASE 4 — STATE, SESSION, AND RECOVERY

Establish one explicit identity mapping between:

- HEAV3NS job.
- HEAV3NS project/workspace.
- HEAV3NS execution session.
- Provider identity and account profile.
- Provider-native session identifier.
- Provider process instance.

The mapping must be durable and unambiguous.

Provider session identifiers must never be treated as interchangeable across providers.

HEAV3NS remains the canonical authority for decisions, execution evidence, job status, and verified outcomes.

Provider caches may be used only according to documented provider semantics and explicit retention policies.

Before implementing cache management, inspect existing HEAV3NS retention, quota, and cleanup mechanisms. Reuse them where appropriate. Do not invent a parallel storage subsystem.

Define recovery behavior for:

- HEAV3NS restart.
- Provider process crash.
- Broken stdio connection.
- Partial JSON-RPC message.
- Lost response.
- Duplicate notification.
- Cancellation during execution.
- Interrupted session creation.
- Interrupted session persistence.
- Provider update during deployment.
- Uncertain task completion.

**Critical requirement:** A lost response must not cause blind task replay. Determine whether the operation is safe to retry using verified provider semantics and HEAV3NS execution evidence.

If the outcome is uncertain, preserve the uncertainty and require reconciliation.

**Deliverable:** Session Lifecycle Specification, Recovery Matrix, and Crash-Reconciliation Tests.

## PHASE 5 — IMPLEMENTATION

Implementation is authorized only after the preceding deliverables are reviewed and accepted.

Implement in this order:

1. Shared ACP transport.
2. Protocol state machine and validation.
3. Supervised process lifecycle.
4. Session identity and lifecycle integration.
5. Capability negotiation.
6. Normalized event interface.
7. Cancellation and failure handling.
8. Antigravity adapter.
9. Grok Build adapter.
10. Independent verification integration.

Each change must be minimal and traceable to an approved contract.

Preserve existing application interfaces wherever possible.

Do not rewrite LUMI.

Do not replace BroccoliDB or BroccoliQueue.

Do not duplicate orchestration or create a parallel canonical session store.

Do not add a separate dashboard, relay, or provider-selection UI unless an existing contract explicitly requires it and the change is separately authorized.

Do not silently substitute headless mode for ACP.

If ACP proves insufficient, document the exact unsupported behavior and stop for an explicit architecture decision before introducing an alternate execution path.

## PHASE 6 — ADVERSARIAL VERIFICATION

Test the shared core independently of either provider.

Then test each provider independently.

Finally, test both providers through the same HEAV3NS execution contract.

### Protocol tests

- Initialization success and failure.
- Unsupported protocol version.
- Invalid JSON.
- Malformed JSON-RPC envelopes.
- Duplicate request IDs.
- Out-of-order responses.
- Unknown methods.
- Unexpected notifications.
- Partial frames.
- Unexpected EOF.
- Oversized messages.
- Stderr noise.
- stdout contamination.
- Provider process exit during an outstanding request.

### Lifecycle tests

- Startup timeout.
- Authentication failure.
- Session creation failure.
- Session loading failure.
- Provider crash.
- Cancellation.
- Repeated cancellation.
- Shutdown timeout.
- Orphan process detection.
- Process cleanup after HEAV3NS restart.

### Isolation tests

- Cross-session filesystem access.
- Cross-project access.
- Credential leakage.
- Provider cache contamination.
- Concurrent provider sessions.
- Resource exhaustion.
- Unauthorized tool execution.
- Network policy violations.

### Recovery tests

- Crash at each meaningful lifecycle transition.
- Lost response after dispatch.
- Duplicate event delivery.
- Restart with incomplete job.
- Uncertain completion.
- Retry after verified safe failure.
- Reconciliation after process termination.

### Provider compatibility tests

For each provider, verify every capability advertised by its adapter against the actual installed binary.

An adapter must never advertise a capability merely because the ACP protocol defines it.

### Outcome verification tests

Test cases where the provider:

- Claims success without making the requested change.
- Makes only part of the requested change.
- Produces malformed output.
- Makes an unauthorized change.
- Completes the operation but fails independent validation.
- Exits successfully after a permission denial.
- Crashes after making a side effect but before returning a result.

Only independently verified outcomes may be committed as successful.

**Deliverable:** Reproducible Test Report with exact commands, versions, test counts, results, and failure evidence.

## PHASE 7 — PERFORMANCE AND OPTIMIZATION

Do not optimize before correctness and isolation are established.

Benchmark:

- Process startup latency.
- ACP initialization latency.
- Session creation and loading.
- Request/response latency.
- Event throughput.
- Streaming latency.
- Cancellation latency.
- Memory consumption.
- CPU consumption.
- Concurrent session behavior.
- Recovery overhead.
- Resource cleanup.

Measure both providers separately and through the shared core.

Separate provider execution time from HEAV3NS integration overhead.

Use reproducible workloads and report distributions, not only averages.

Do not claim an optimization unless a baseline and repeatable measurement demonstrate it.

Optimization must not weaken protocol validation, isolation, durability, or verification.

**Deliverable:** Baseline and Post-Integration Benchmark Report.

## PHASE 8 — RELEASE, ROLLBACK, AND ACCEPTANCE

Before release:

1. Record binary identity, version, and integrity information where supported.
2. Pin the tested provider versions.
3. Validate compatibility before rollout.
4. Use staged rollout.
5. Preserve the last known-good version.
6. Verify rollback behavior.
7. Ensure provider updates cannot silently invalidate the compatibility contract.
8. Review provider licensing and applicable data-handling requirements.
9. Publish a clear list of supported and unsupported capabilities.

Do not assume that provider self-update mechanisms are compatible with HEAV3NS version control. Verify the actual behavior and available controls.

### Final acceptance gates

| Gate                 | Acceptance condition                                        |
| -------------------- | ----------------------------------------------------------- |
| Repository integrity | Existing contracts identified and preserved                 |
| Provider evidence    | Both provider behaviors independently documented            |
| Protocol             | ACP state machine and transport tests pass                  |
| Compatibility        | No unsupported capability advertised                        |
| Security             | Isolation and permission tests pass                         |
| Session integrity    | Provider sessions map unambiguously to HEAV3NS sessions     |
| Durability           | Interrupted jobs reconcile without blind replay             |
| Lifecycle            | No orphan processes or unbounded output                     |
| Verification         | Claimed success independently validated                     |
| Performance          | Reproducible baseline and overhead report                   |
| Release              | Version pinning and rollback demonstrated                   |
| Documentation        | Architecture, operations, limitations, and evidence updated |

Any failed critical gate blocks release.

Any unknown security or state-integrity behavior blocks the affected execution path.

Do not report a partial pass as a complete pass.

---

## AGENT REPORTING REQUIREMENTS

Maintain a decision and evidence ledger throughout the commission.

Every material claim must include:

- Claim.
- Evidence source.
- Exact source location or command.
- Reproduction procedure.
- Result.
- Confidence classification: verified, disproven, or unknown.
- Architectural consequence.
- Remaining blocker.

Keep verified facts, design decisions, hypotheses, and unresolved questions in separate sections.

Never promote a hypothesis into an implementation requirement without evidence.

Never conceal a failed test behind an aggregate passing count.

Never report an implementation as complete merely because it compiles.

Never report a provider as integrated merely because its process starts.

Never report a task as successful merely because the provider says it succeeded.

## EXECUTION ORDER

**Audit → Provider Forensics → Contract → Security → State and Recovery → Implementation → Adversarial Verification → Benchmark → Release.**

Do not skip ahead.

Do not implement around missing evidence.

Do not invent a fallback.

Do not weaken an acceptance gate to make the commission pass.

The goal is not merely to make two agents connect.

The goal is to establish a provider integration that HEAV3NS can supervise, constrain, recover, verify, and trust without surrendering architectural authority.

**The commission is accepted only when the evidence demonstrates that the integration behaves according to its contracts under normal operation, adversarial conditions, and failure recovery.**

## **4. What makes this pass materially stricter**

Three changes matter most:

1. **Capability claims are now evidence-backed.** ACP support does not mean equivalent ACP support. Each adapter advertises only capabilities proven against that installed provider.
2. **Execution success is separated from provider success claims.** The provider can report completion; HEAV3NS independently determines whether the requested outcome actually happened.
3. **The agent cannot code its way around missing information.** Repository access, provider behavior, security boundaries, and recovery semantics are blocking evidence gates.

One additional scrutiny point: Antigravity's README describes interaction-data collection and an opt-out mechanism. That deserves a documented data-governance review before any commercial deployment or redistribution decision. Grok Build's first-party Apache-2.0 licensing also does not automatically relicense its third-party dependencies. Those need separate checks, not assumptions.

**My recommendation:** Do not authorize implementation on the strength of the two ACP launch commands alone. Authorize Phase 0 and Phase 1 first. Once the existing HEAV3NS contracts and both provider implementations are actually inspected, the agent can produce a concrete, source-grounded implementation plan. That is how we stop playing whack-a-mole: every unknown gets resolved, rejected, or explicitly deferred before it can become a hidden assumption.
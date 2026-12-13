$(function () {

    console.log("Create PrettyGCode View Model");
    function PrettyGCodeViewModel(parameters) {
        var self = this;
        self.printerProfiles = parameters[2];
        self.controlViewModel = parameters[3];

        //Parse terminal data for file and pos updates.
        var curJobName = "";
        var durJobDate = 0;//use date of file to check for update. 
        function updateJob(job) {

            if (durJobDate != job.file.date) {
                curJobName = job.file.path;
                durJobDate = job.file.date;
                if (viewInitialized && gcodeProxy) {
                    gcodeProxy.loadGcode('downloads/files/local/' + curJobName);
                    printHeadSim = new PrintHeadSimulator();

                    //terminalGcodeProxy = new GCodeParser();
                    //terminalGcodeProxy;//used to display gcode actualy sent to printer.
                }
            }

        }
        self.fromHistoryData = function (data) {
            if (!viewInitialized)
                return;

            updateJob(data.job);
        };

        /* Arc Interpolation Parameters */
        self.mm_per_arc_segment = 1.0;  // The absolute longest length of an interpolated segment
        self.min_arc_segments = 20;  // The minimum number of interpolated segments in a full circle, 0 to disable
        // The absolute minimum length of an interpolated segment.
        // Limited by mm_per_arc_segment as a max and min_arc_segments as a minimum, 0 to disable
        self.min_mm_per_arc_segment = 0.1;
        // This controls how many arcs will be drawn before the exact position of the
        // next segment is recalculated.  Reduces the number of sin/cos calls.
        // 0 to disable
        self.n_arc_correction = 24;

        // A function to interpolate arcs into straight segments.  Returns an array of positions
        self.interpolateArc = function (state, arc) {
            // This is adapted from the Marlin arc interpolation routine found at
            // https://github.com/MarlinFirmware/Marlin/
            // The license can be found here: https://github.com/MarlinFirmware/Marlin/blob/2.0.x/LICENSE
            // This allows the rendered arcs to be VERY close to what would be printed,
            // depending on the firmware settings.

            // Create vars to hold the initial and current position so we don't affect the state
            var initial_position = {}, current_position = {};
            Object.assign(initial_position, state)
            Object.assign(current_position, state)
            // Create the results which contain the copied initial position
            var interpolated_segments = [initial_position];

            // note that arc.is_clockwise determines if this is a G2, else it is a G3
            // I'm going to also extract all the necessary variables up front to make this easier
            // to convert from the source c++ arc interpolation code

            // Convert r format to i j format if necessary
            // I have no code like this to test, so I am not 100% sure this will work as expected
            // commenting out for now
            /*
            if (arc.r)
            {

                if (arc.x != current_position.x || arc.y != current_position.y) {
                    var vector = {x: (arc.x - current_position.x)/2.0, y: (arc.y - current_position.y)/2.0};
                    var e = arc.is_clockwise ^ (arc.r < 0) ? -1 : 1;
                    var len = Math.sqrt(Math.pow(vector.x,2) + Math.pow(vector.y,2));
                    var h2 = (arc.r - len) * (arc.r + len);
                    var h = (h2 >= 0) ? Math.sqrt(h2) : 0.0;
                    var bisector = {x: -1.0*vector.y, y: vector.x };
                    arc.i = (vector.x + bisector.x) / len * e * h;
                    arc.j = (vector.y + bisector.y) / len * e * h;
                }
            }*/

            // Calculate the radius, we will be using it a lot.
            var radius = Math.hypot(arc.i, arc.j);
            // Radius Vector
            var v_radius = { x: -1.0 * arc.i, y: -1.0 * arc.j };
            // Center of arc
            var center = { x: current_position.x - v_radius.x, y: current_position.y - v_radius.y };
            // Z Travel Total
            var travel_z = arc.z - current_position.z;
            // Extruder Travel
            var travel_e = arc.e - current_position.e;
            // Radius Target Vector
            var v_radius_target = { x: arc.x - center.x, y: arc.y - center.y };

            var angular_travel_total = Math.atan2(
                v_radius.x * v_radius_target.y - v_radius.y * v_radius_target.x,
                v_radius.x * v_radius_target.x + v_radius.y * v_radius_target.y
            );
            // Having a positive angle is convenient here.  We will make it negative later
            // if we need to.
            if (angular_travel_total < 0) { angular_travel_total += 2.0 * Math.PI }

            // Copy our mm_per_arc_segments var because we may be modifying it for this arc
            var mm_per_arc_segment = self.mm_per_arc_segment;

            // Enforce min_arc_segments if it is greater than 0
            if (self.min_arc_segments > 0) {
                mm_per_arc_segment = (radius * ((2.0 * Math.PI) / self.min_arc_segments));
                // We will need to enforce our max segment length later, flag this
            }

            // Enforce the minimum segment length if it is set
            if (self.min_mm_per_arc_segment > 0) {
                if (mm_per_arc_segment < self.min_mm_per_arc_segment) {
                    mm_per_arc_segment = self.min_mm_per_arc_segment;
                }
            }

            // Enforce the maximum segment length
            if (mm_per_arc_segment > self.mm_per_arc_segment) {
                mm_per_arc_segment = self.mm_per_arc_segment;
            }

            // Adjust the angular travel if the direction is clockwise
            if (arc.is_clockwise) { angular_travel_total -= (2.0 * Math.PI); }

            // Compensate for a full circle, which would give us an angle of 0 here
            // We want that to be 2Pi.  Note, full circles are bad in 3d printing, but they
            // should still render correctly
            if (current_position.x == arc.x && current_position.y == arc.y && angular_travel_total == 0) {
                angular_travel_total += 2.0 * Math.PI;
            }

            // Now it's time to calculate the mm of total travel along the arc, making sure we take Z into account
            var mm_of_travel_arc = Math.hypot(angular_travel_total * radius, Math.abs(travel_z));

            // Get the number of segments total we will be generating
            var num_segments = Math.ceil(mm_of_travel_arc / mm_per_arc_segment);

            // Calculate xy_segment_theta, z_segment_theta, and e_segment_theta
            // This is the distance we will be moving for each interpolated segment
            var xy_segment_theta = angular_travel_total / num_segments;
            var z_segment_theta = travel_z / num_segments;
            var e_segment_theta = travel_e / num_segments;

            // Time to interpolate!
            if (num_segments > 1) {
                // it's possible for num_segments to be zero.  If that's true, we just need to draw a line
                // from the start to the end coordinates, and this isn't needed.

                // I am NOT going to use the small angel approximation for sin and cos here, but it
                // could be easily added if performance is a problem.  Here is code for this if it becomes
                // necessary:
                //var sq_theta_per_segment = theta_per_segment * theta_per_segment;
                //var sin_T = theta_per_segment - sq_theta_per_segment * theta_per_segment / 6;
                //var cos_T = 1 - 0.5f * sq_theta_per_segment; // Small angle approximation
                var cos_t = Math.cos(xy_segment_theta);
                var sin_t = Math.sin(xy_segment_theta);
                var r_axisi;

                // We are going to correct sin and cos only occasionally to reduce cpu usage
                var count = 0;
                // Loop through each interpolated segment, minus the endpoint which will be handled separately
                for (var i = 1; i < num_segments; i++) {

                    if (count < self.n_arc_correction) {
                        // not time to recalculate X and Y.
                        // Apply the rotational vector
                        r_axisi = v_radius.x * sin_t + v_radius.y * cos_t;
                        v_radius.x = v_radius.x * cos_t - v_radius.y * sin_t;
                        v_radius.y = r_axisi;
                        count++;
                    }
                    else {
                        // Arc correction to radius vector. Computed only every N_ARC_CORRECTION increments.
                        // Compute exact location by applying transformation matrix from initial radius vector(=-offset).
                        var sin_ti = Math.sin(i * xy_segment_theta);
                        var cos_ti = Math.cos(i * xy_segment_theta);
                        v_radius.x = (-1.0 * arc.i) * cos_ti + arc.j * sin_ti;
                        v_radius.y = (-1.0 * arc.i) * sin_ti - arc.j * cos_ti;
                        count = 0;
                    }

                    // Draw the segment
                    var line = {
                        x: center.x + v_radius.x,
                        y: center.y + v_radius.y,
                        z: current_position.z + z_segment_theta,
                        e: current_position.e + e_segment_theta,
                        f: arc.f
                    };
                    /*console.debug(
                        "Arc Segment " + i.toString() + ":" +
                        " X" + line.x.toString() +
                        " Y" + line.y.toString() +
                        " Z" + line.z.toString() +
                        " E" + line.e.toString() +
                        " F" + line.f.toString()
                    );*/
                    interpolated_segments.push(line);

                    // Update the current state
                    current_position.x = line.x;
                    current_position.y = line.y;
                    current_position.z = line.z;
                    current_position.e = line.e;
                }
            }
            // Move to the target position
            var line = {
                x: arc.x,
                y: arc.y,
                z: arc.z,
                e: arc.e,
                f: arc.f
            };
            interpolated_segments.push(line);
            //Done!!!
            return interpolated_segments;
        };

        //used to animate the nozzle position in response to terminal messages
        function PrintHeadSimulator() {
            var buffer = [];
            var HeadState = function () {
                this.position = new THREE.Vector3(0, 0, 0);
                this.rate = 5.0 * 60;
                this.extrude = false;
                this.relative = false;
                //this.lastExtrudedZ=0;//used to better calc layer number
                this.layerLineNumber = 0;
                this.clone = function () {
                    var newState = new HeadState();
                    newState.position.copy(this.position);
                    newState.rate = this.rate;
                    newState.extrude = this.extrude;
                    newState.relative = this.relative;
                    //newState.lastExtrudedZ=this.lastExtrudedZ;
                    newState.layerLineNumber = this.layerLineNumber;
                    return (newState);
                }
            };
            var curState = new HeadState();
            var curEnd = new HeadState();
            var parserCurState = new HeadState();

            var observedLayerCount = 0;
            var parserLayerLineNumber = 0;
            var parserLastExtrudedZ = 0;

            var curLastExtrudedZ = 0;

            parserCurState.extrude = true;


            this.getCurPosition = function () {
                return ({ position: curState.position, layerZ: curLastExtrudedZ, lineNumber: curState.layerLineNumber });
            }

            this.getBufferStats = function () {
                return (buffer.length);
            }
            //
            //var currentFileOffset=0;

            //add gcode command to the buffer
            this.addCommand = function (cmd) {
                //currentFileOffset+=cmd.length;
                if (buffer.length > 1000) {
                    console.log("PrintHeadSimulator buffer overflow")
                    return;
                }
                var is_g0_g1 = cmd.indexOf(" G0") > -1 || cmd.indexOf(" G1") > -1;
                var is_g2_g3 = !is_g0_g1 && cmd.indexOf(" G2") > -1 || cmd.indexOf(" G3") > -1;
                if (is_g0_g1 || is_g2_g3) {
                    var parserPreviousState = {};
                    // If this is a g2/g3, we need to know the previous state to interpolate the arcs
                    if (is_g2_g3) { parserPreviousState = Object.assign(parserPreviousState, parserCurState); }
                    // Extract x, y, z, f and e
                    var x = parseFloat(cmd.split("X")[1])
                    if (!Number.isNaN(x)) {
                        if (parserCurState.relative)
                            parserCurState.position.x += x;
                        else
                            parserCurState.position.x = x;
                    }
                    var y = parseFloat(cmd.split("Y")[1])
                    if (!Number.isNaN(y)) {
                        if (parserCurState.relative)
                            parserCurState.position.y += y;
                        else
                            parserCurState.position.y = y;
                    }
                    var z = parseFloat(cmd.split("Z")[1])
                    if (!Number.isNaN(z)) {
                        if (parserCurState.relative)
                            parserCurState.position.z += z;
                        else
                            parserCurState.position.z = z;
                    }
                    var f = parseFloat(cmd.split("F")[1])
                    if (!Number.isNaN(f)) {
                        parserCurState.rate = f;
                    }
                    var e = parseFloat(cmd.split("E")[1])
                    if (!Number.isNaN(e)) {
                        parserCurState.extrude = true;
                        if (parserLastExtrudedZ != parserCurState.position.z) {
                            //new layer (probably)
                            //observedLayerCount++
                            //console.log("New layer Z."+parserCurState.position.z+" File offset:"+currentFileOffset)
                            parserLayerLineNumber = 0;
                            parserLastExtrudedZ = parserCurState.position.z;
                        }
                        else
                            parserLayerLineNumber++;
                    } else {
                        parserCurState.extrude = false;
                    }
                    parserCurState.layerLineNumber = parserLayerLineNumber;

                    // if this is a g0/g1, push the state to the buffer
                    if (is_g0_g1) { buffer.push(parserCurState.clone()); }
                    else {
                        // This is a g2/g3, so we need to do things a bit differently.
                        // Extract I and J, R, and is_clockwise
                        var is_clockwise = cmd.indexOf(" G2") > -1;
                        var i = parseFloat(cmd.split("I")[1]);
                        var j = parseFloat(cmd.split("J")[1]);
                        var r = parseFloat(cmd.split("R")[1]);
                        var arc = {
                            // Get X Y and Z from the previous state if it is not
                            // provided
                            x: this.getCurrentCoordinate(x, parserPreviousState.position.x),
                            y: this.getCurrentCoordinate(y, parserPreviousState.position.y),
                            z: this.getCurrentCoordinate(z, parserPreviousState.position.z),
                            // Set I and J and R to 0 if they are not provided.
                            i: this.getCurrentCoordinate(i, 0),
                            j: this.getCurrentCoordinate(j, 0),
                            r: this.getCurrentCoordinate(r, 0),
                            // K omitted, not sure what that's supposed to do
                            //k: k !== undefined ? k : 0,
                            // Since the amount extruded doesn't really matter, set it to 1 if we are extruding,
                            // We don't want undefined values going into the arc interpolation routine
                            e: this.getCurrentCoordinate(e, parserPreviousState.extrude ? 1 : 0),
                            f: this.getCurrentCoordinate(r, parserPreviousState.rate),
                            is_clockwise: is_clockwise
                        };
                        // Need to handle R maybe
                        var segments = self.interpolateArc(parserPreviousState, arc);
                        for (var index = 1; index < segments.length; index++) {
                            var cur_segment = segments[index];
                            var cur_state = parserCurState.clone();
                            cur_state.position = new THREE.Vector3(cur_segment.x, cur_segment.y, cur_segment.z);
                            buffer.push(cur_state);
                        }
                    }
                } else if (cmd.indexOf(" G90") > -1) {
                    //G90: Set to Absolute Positioning
                    parserCurState.relative = false;
                } else if (cmd.indexOf(" G91") > -1) {
                    //G91: Set to state.relative Positioning
                    parserCurState.relative = true;
                }

            }
            //window.myMaxRate=120.0; 
            //window.fudge=7; 

            // Handle undefined and NaN for current coordinates.
            this.getCurrentCoordinate = function (cmdCoord, prevCoord) {
                if (cmdCoord === undefined || isNaN(cmdCoord)) { cmdCoord = prevCoord; }
                return cmdCoord;
            }
            //Update the printhead position based on time elapsed.
            this.updatePosition = function (timeStep) {

                //Convert the gcode feed rate (in MM/per min?) to rate per second.
                var rate = curState.rate / 60.0;

                //rate=rate/2;//todo. why still too fast?

                //adapt rate to keep up with buffer.
                //todo. Make dist based rather than just buffer size.
                if (buffer.length > 10) {
                    rate = rate * (buffer.length / 5.0);
                    //console.log(["Too Slow ",rate,buffer.length])
                }
                if (buffer.length < 5) {
                    rate = rate * (1.0 / (buffer.length * 5.0));
                    //console.log(["Too fast ",rate,buffer.length])
                }
                //rate=Math.min(rate,window.myMaxRate);
                //dist head needs to travel this frame
                var dist = rate * timeStep
                while (buffer.length > 0 && dist > 0)//while some place to go and some dist left.
                {
                    //direction
                    var vectToCurEnd = curEnd.position.clone().sub(curState.position);
                    var distToEnd = vectToCurEnd.length();
                    if (dist < distToEnd)//Inside current line?
                    {
                        //move pos the distance along line
                        vectToCurEnd.setLength(dist);
                        curState.position.add(vectToCurEnd);
                        dist = 0;//all done 
                    } else {
                        //move pos to end point.
                        curState.position.copy(curEnd.position);
                        curState.rate = curEnd.rate;
                        //subract dist for next loop.
                        dist = dist - distToEnd;

                        //draw segment
                        //todo.

                        //update lastZ for display of layers. 
                        if (curEnd.extrude && curEnd.position.z != curLastExtrudedZ) {
                            curLastExtrudedZ = curEnd.position.z;
                        }
                        //console.log([curState.position.z,curState.layerLineNumber])

                        //start on next buffer command
                        buffer.shift();
                        if (buffer.length > 0) {
                            curEnd = buffer[0];
                            curState.layerLineNumber = curEnd.layerLineNumber;
                        }
                    }
                }
            }
        }

        var printHeadSim = new PrintHeadSimulator();
        var curPrinterState = null;
        var curPrintFilePos = 0;
        self.fromCurrentData = function (data) {

            //Dont do anything if view not initalized
            if (!viewInitialized)
                return;

            //update current loaded model.
            updateJob(data.job);
            if (curPrinterState && curPrinterState.text != data.state.text) {
                //console.log(["Printer state changed: ",curPrinterState.text," -> ",data.state.text])
                if (data.state.text.startsWith("Operational")) {
                    //console.log("Resetting print simulation");
                    printHeadSim = new PrintHeadSimulator();
                }
            }
            curPrinterState = data.state;


            curPrintFilePos = data.progress.filepos;

            //parse logs position data for simulator
            if (data.logs.length) {
                data.logs.forEach(function (e, i) {
                    if (e.startsWith("Send:")) {
                        //console.log(["GCmd:",e]);
                        if (printHeadSim)
                            printHeadSim.addCommand(e);

                        //Strip out the extra stuff in the terminal line.
                        //match second space to * character. I hate regexp.
                        if (terminalGcodeProxy) {
                            var reg = new RegExp('(?<=\\s\\S*\\s).[^*]*', 'g');
                            var matches = e.match(reg);
                            if (matches && matches.length > 0)
                                terminalGcodeProxy.parse(matches[0] + '\n');
                        }
                    }
                    else if (e.startsWith("Recv: T:")) {
                        //console.log(["GCmd:",e]);
                        let parts = e.substr(6).split("@");//remove Recv: and checksum.
                        let temps = parts[0];
                        let statusStr = temps;//+" Buffer:"+printHeadSim.getBufferStats()
                        $(".pgstatus").text(statusStr);

                    }
                })
            }
        };

        self.updateCss = function (newCss) {
            //alert(this)
            var newCss = $("#pg_add_css").val();
            console.log(["Update css:", newCss]);
            localStorage.setItem('pg_add_css_val', newCss)
            $("#pgcss").html(newCss);

        }
        self.onAfterBinding = function () {
            console.log("onAfterBinding")

            //var addCss=$("#add_css").val();
            $("<style id='pgcss'>")
                .prop("type", "text/css")
                .html("")
                .appendTo("head");

            var css = localStorage.getItem('pg_add_css_val')
            if (css) {
                $("#pgcss").html(css);
                $("#pg_add_css").val(css);
            }
        };
        self.onEventFileSelected = function (payload) {
            //console.log(["onEventFileSelected ",payload])
        }

        //Scene globals
        var camera, cameraControls, cameraLight;
        var scene, renderer;
        var lightBackground, darkBackground;
        var gcodeProxy;//used to display loaded gcode.

        var terminalGcodeProxy;//todo remove(prob not used anymore). used to display gcode actualy sent to printer.
        var cubeCamera;//todo make reflections optional.
        var nozzleModel;

        var clock;
        var dimensionsGroup;
        var sceneBounds = new THREE.Box3();
        //todo. Are these needed?
        var gcodeWid = 0;
        var gcodeHei = 0;
        let pixelRatioForSize = () => 1;
        var gui;

        var forceNoSync = false;//used to override sync when user drags slider. Todo. Better way to handle this?

        var currentLayerNumber = 0;

        //settings that are saved between sessions
        var PGSettings = function () {
            this.showMirror = false;//default changed
            this.fatLines = true;//default changed
            //this.reflections=false;//remove this
            this.darkMode = false;
            this.syncToProgress = true;
            this.orbitWhenIdle = false;
            this.reloadGcode = function () {
                if (gcodeProxy && curJobName != "")
                    gcodeProxy.loadGcode('downloads/files/local/' + curJobName);
            };
            this.showState = true;
            this.showWebcam = false;
            this.showFiles = false;
            this.showDash = false;
            this.antialias = true;

            this.showNozzle = true;
            this.highlightCurrentLayer = true;
        };
        var pgSettings = new PGSettings();

        function updateWindowStates() {
            if (pgSettings.showState) {
                $("#state_wrapper").removeClass("pghidden");
            }
            else {
                $("#state_wrapper").addClass("pghidden");
            }
            if (pgSettings.showFiles) {
                $("#files_wrapper").removeClass("pghidden");
            }
            else {
                $("#files_wrapper").addClass("pghidden");
            }
            if (pgSettings.showWebcam) {
                $(".gwin #webcam_rotator").removeClass("pghidden");
            }
            else {
                $(".gwin #webcam_rotator").addClass("pghidden");
            }
            if (pgSettings.showDash) {
                $("#tab_plugin_dashboard").removeClass("pghidden");
            }
            else {
                $("#tab_plugin_dashboard").addClass("pghidden");
            }
        }

        var bedVolume = {
            depth: 0,
            formFactor: "",
            height: 0,
            origin: "",
            width: 0,
        };
        var viewInitialized = false;
        self.onTabChange = function (current, previous) {

            if (current == "#tab_plugin_prettygcode") {
                if (!viewInitialized) {
                    viewInitialized = true;

                    //Watch for bed volume changes
                    self.printerProfiles.currentProfileData.subscribe(
                        function () {
                            //get new build volume.
                            updateBedVolume();
                            //update scene if any
                            updateGridMesh();

                            //Needed in case center has changed.
                            resetCamera();
                        });


                    //get current (possibly default) printer build volume.
                    updateBedVolume();

                    //console.log(["bedVolume",bedVolume]);

                    if (true) {
                        //simple gui
                        dat.GUI.TEXT_OPEN = "View Options"
                        dat.GUI.TEXT_CLOSED = "View Options"
                        gui = new dat.GUI({ autoPlace: false, name: "View Options", closed: false, closeOnTop: true, useLocalStorage: true });

                        //Override default storage location to fix bug with tabs.
                        //Not working
                        //gui.setLocalStorageHash("PrettyGCodeSettings");

                        gui.useLocalStorage = true;
                        // var guielem = $("<div id='mygui' style='position:absolute;right:95px;top:20px;opacity:0.8;z-index:5;'></div>");

                        // $('.gwin').prepend(guielem)

                        $('#mygui').append(gui.domElement);

                        gui.remember(pgSettings);
                        gui.add(pgSettings, 'syncToProgress').onFinishChange(function () {
                            if (pgSettings.syncToProgress) {
                                //                                syncLayerToZ();
                            }
                        });

                        gui.add(pgSettings, 'darkMode').onFinishChange(function (checked) {
                            var color = checked ? darkBackground : lightBackground;
                            scene.background = new THREE.Color(color);

                            // Apply dark mode CSS class
                            if (checked) {
                                $(".page-container").addClass("pgdarkmode");
                            } else {
                                $(".page-container").removeClass("pgdarkmode");
                            }

                            renderer.render(scene, camera);
                        });

                        gui.add(pgSettings, 'showMirror').onFinishChange(pgSettings.reloadGcode);
                        gui.add(pgSettings, 'orbitWhenIdle');
                        gui.add(pgSettings, 'fatLines').onFinishChange(pgSettings.reloadGcode);
                        //gui.add(pgSettings, 'reflections');
                        gui.add(pgSettings, 'antialias').onFinishChange(function () {
                            new PNotify({
                                title: "Reload page required",
                                text: "Antialias chenges won't take effect until you refresh the page",
                                type: "info"

                            });
                            //alert("Antialias chenges won't take effect until you refresh the page");
                        });

                        gui.add(pgSettings, 'showNozzle');

                        //gui.add(pgSettings, 'reloadGcode');

                        var folder = gui.addFolder('Windows');//hidden.
                        folder.add(pgSettings, 'showState').onFinishChange(updateWindowStates).listen();
                        folder.add(pgSettings, 'showWebcam').onFinishChange(updateWindowStates).listen();
                        folder.add(pgSettings, 'showFiles').onFinishChange(updateWindowStates).listen();
                        folder.add(pgSettings, 'showDash').onFinishChange(updateWindowStates).listen();

                        //dont show Windows. Automatically handled by toggle buttons
                        $(folder.domElement).attr("hidden", true);

                        // Apply dark mode on initial load if enabled
                        if (pgSettings.darkMode) {
                            $(".page-container").addClass("pgdarkmode");
                        }

                    }

                    initThree();

                    //load Nozzle model.
                    var objloader = new THREE.OBJLoader();
                    objloader.load('plugin/prettygcode/static/js/models/ExtruderNozzle.obj', function (obj) {
                        obj.quaternion.setFromEuler(new THREE.Euler(Math.PI / 2, 0, 0));
                        obj.scale.setScalar(0.1)
                        obj.position.set(0, 0, 10);
                        obj.name = "nozzle";
                        var nozzleMaterial = new THREE.MeshStandardMaterial({
                            metalness: 1,   // between 0 and 1
                            roughness: 0.5, // between 0 and 1
                            envMap: cubeCamera.renderTarget.texture,
                            color: new THREE.Color(0xba971b),
                            //flatShading:false,
                        });
                        obj.children.forEach(function (e, i) {
                            if (e instanceof THREE.Mesh) {
                                e.material = nozzleMaterial;
                                //e.geometry.computeVertexNormals();
                            }
                        })
                        nozzleModel = obj;
                        scene.add(obj);
                    });

                    //GCode loader.
                    gcodeProxy = new GCodeParser();
                    var gcodeObject = gcodeProxy.getObject();
                    gcodeObject.position.set(-0, -0, 0);
                    scene.add(gcodeObject);

                    if (curJobName != "")
                        gcodeProxy.loadGcode('downloads/files/local/' + curJobName);

                    if (false) {
                        //terminal parser
                        terminalGcodeProxy = new GCodeParser();
                        terminalGcodeProxy.addSegment = function (p1, p2) {
                            //console.log(["addSegment",p1,p2])
                            if (currentLayer === undefined) {
                                newLayer(p1);
                            }
                        }
                        var terminalGcodeObject = terminalGcodeProxy.getObject();
                        terminalGcodeObject.position.set(100, -0, 0);
                        scene.add(terminalGcodeObject);
                    }

                    //note this is an octoprint version of a bootstrap slider. not a jquery ui slider. 
                    $('.gwin').append($('<div id="myslider-vertical" style=""></div>'));
                    $("#myslider-vertical").slider({
                        id: "myslider",
                        orientation: "vertical",
                        reversed: true,
                        range: "min",
                        min: 0,
                        max: 100,
                        value: 100,
                    }).on("slide", function (event, ui) {
                        currentLayerNumber = event.value;
                        $("#myslider .slider-handle").text(currentLayerNumber);
                    }).on("slideStart", function (event, ui) {
                        //console.log("slideStart");
                        forceNoSync = true;
                    }).on("slideStop", function (event, ui) {
                        //console.log("slideStop");
                        currentLayerNumber = event.value;
                        forceNoSync = false;
                    });
                    $("#myslider").attr("style", "height:90%;position:absolute;top:5%;right:20px")



                    //Create a web camera inset for the view. 
                    var camView = $("#webcam_rotator").clone();
                    let img = camView.find("#webcam_image")
                    img.attr("id", "pg_webcam_image")
                    $(".gwin").append(camView)

                    //check url for fullscreen mode
                    if (urlParam("fullscreen"))
                        $(".page-container").addClass("pgfullscreen");

                    //setup window toggle buttons
                    $(".fstoggle").on("click", function () {
                        $(".page-container").toggleClass("pgfullscreen");
                    });
                    $(".pgsettingstoggle").on("click", function () {
                        $("#mygui").toggleClass("pghidden");
                    });
                    $(".pgstatetoggle").on("click", function () {
                        pgSettings.showState = !pgSettings.showState;
                        updateWindowStates();
                    });
                    $(".pgfilestoggle").on("click", function () {
                        pgSettings.showFiles = !pgSettings.showFiles;
                        updateWindowStates();
                    });
                    $(".pgcameratoggle").on("click", function () {
                        pgSettings.showWebcam = !pgSettings.showWebcam;
                        updateWindowStates();
                    });
                    $(".pgdashtoggle").on("click", function () {
                        pgSettings.showDash = !pgSettings.showDash;;
                        updateWindowStates();
                    });
                    updateWindowStates();
                }

                //Activate webcam view in window. 
                // Use modern OctoPrint webcam API if available (OctoPrint 1.9+)
                var webcamUrl = null;
                if (self.settings && self.settings.webcam && self.settings.webcam.streamUrl) {
                    webcamUrl = self.settings.webcam.streamUrl();
                }

                // Fallback to legacy API if modern API not available
                if (!webcamUrl) {
                    webcamUrl = "/webcam/?action=stream";
                }

                $(".gwin #pg_webcam_image").attr("src", webcamUrl + "&" + Math.random());

                // Ensure webcam is enabled even if controlViewModel isn't ready yet
                if (self.controlViewModel && typeof self.controlViewModel._enableWebcam === 'function') {
                    self.controlViewModel._enableWebcam();
                }

            } else if (previous == "#tab_plugin_prettygcode") {
                //todo. disable animation 

                //Disable camera when tab isnt visible.
                $(".gwin #pg_webcam_image").attr("src", "")
                if (self.controlViewModel && typeof self.controlViewModel._disableWebcam === 'function') {
                    self.controlViewModel._disableWebcam();
                }
            }

            // Re-enable webcam for control tab if it exists
            if (self.controlViewModel && typeof self.controlViewModel._enableWebcam === 'function') {
                self.controlViewModel._enableWebcam();
            }
        };

        //util function
        String.prototype.hashCode = function () {
            var hash = 0, i, chr;
            if (this.length === 0) return hash;
            for (i = 0; i < this.length; i++) {
                chr = this.charCodeAt(i);
                hash = ((hash << 5) - hash) + chr;
                hash |= 0; // Convert to 32bit integer
            }
            return hash;
        };

        //util function
        urlParam = function (name) {
            var results = new RegExp('[?&]' + name + '=([^&#]*)').exec(window.location.href);
            if (results == null) {
                return null;
            }
            return decodeURI(results[1]) || 0;
        }

        //Handle "focus" url param. Not used anymore.
        var focus = urlParam("focus");
        if (focus != null) {
            console.log("Focusing on:" + focus);
            $("body").children().hide();
            $("#webcam_container").hide();
            if (!focus.startsWith("."))
                focus = "#" + focus;
            var el = $(focus)[0];
            $("body").prepend(el);
        }

        function updateBedVolume() {
            var currentProfileData = self.printerProfiles.currentProfileData();
            if (!currentProfileData || !currentProfileData.volume) {
                return;
            }

            var volume = currentProfileData.volume;
            //console.log([arguments.callee.name,volume]);

            if (typeof volume.custom_box === "function") //check for custom bounds.
            {
                bedVolume = {
                    width: volume.width(),
                    height: volume.height(),
                    depth: volume.depth(),
                    origin: volume.origin(),
                    formFactor: volume.formFactor(),
                };
            }
            else {
                //console.log(["volume.custom_box",volume.custom_box]);
                bedVolume = {
                    width: volume.custom_box.x_max() - volume.custom_box.x_min(),
                    height: volume.custom_box.z_max() - volume.custom_box.z_min(),
                    depth: volume.custom_box.y_max() - volume.custom_box.y_min(),
                    origin: volume.origin(),
                    formFactor: volume.formFactor(),
                };
            }
        }

        function GCodeParser() {
            const group = new THREE.Group();
            group.name = 'gcode';
            this.getObject = () => group;
            let request;
            let normal, highlight, shadow;
            let lastLayer;
            let mirrored;

            function show(child, count, selected) {
                child.visible = count > 0;
                if (shadow && child.userData.layerNumber === 1) shadow.visible = child.visible;
                child.material = selected ? highlight : normal;
                if (child.isLineSegments) child.geometry.setDrawRange(0, count * 2);
                else child.geometry.maxInstancedCount = count;
            }

            this.syncGcodeObjToLayer = function (number) {
                if (number === lastLayer) return false;
                lastLayer = number;
                for (const child of group.children) {
                    const { layerNumber, numLines } = child.userData;
                    show(child, layerNumber <= number ? numLines : 0,
                        layerNumber === number && number < group.children.length);
                }
                return true;
            };

            this.syncGcodeObjToFilePos = function (position) {
                lastLayer = undefined;
                let active = 0;
                for (const child of group.children) {
                    const { filePositions, numLines } = child.userData;
                    let count = 0;
                    if (position >= filePositions[filePositions.length - 1]) count = numLines;
                    else if (position >= filePositions[0]) {
                        while (count < filePositions.length && filePositions[count] <= position) count++;
                        if (mirrored) count *= 2;
                    }
                    if (count) active = child.userData.layerNumber;
                    show(child, count, count < numLines);
                }
                return active;
            };

            function clearPreview() {
                for (const child of group.children) child.geometry.dispose();
                while (group.children.length) group.remove(group.children[group.children.length - 1]);
                if (shadow) {
                    scene.remove(shadow);
                    shadow.material.map.dispose();
                    shadow.material.dispose();
                    shadow.geometry.dispose();
                    shadow = null;
                }
                normal?.dispose();
                if (highlight !== normal) highlight?.dispose();
                normal = highlight = undefined;
                lastLayer = undefined;
                currentLayerNumber = 0;
                $("#myslider-vertical").slider("setMax", 0).slider("setValue", 0);
                $("#bb-play-btn").prop("disabled", true);
            }

            this.loadGcode = async function (url) {
                if (request) request.abort();
                request = new AbortController();
                const signal = request.signal;
                clearPreview();
                $("#bb-load-error").prop("hidden", true);
                try {
                    const { readToolpath, layerMesh, beadMaterial, previewPixelRatio, contactShadow } = await import('./toolpath.js');
                    pixelRatioForSize = previewPixelRatio;
                    const response = await fetch(new Request(url), { signal });
                    if (!response.ok) throw new Error('G-code request failed: ' + response.status);
                    const { layers, colors } = await readToolpath(response, signal,
                        window.BambuddyPrettyGCode.getArchiveColors());
                    if (signal.aborted) return;
                    if (!layers.length) throw new Error('No printable toolpaths found');
                    const thin = !pgSettings.fatLines || !renderer.extensions.get('ANGLE_instanced_arrays');
                    mirrored = pgSettings.showMirror;
                    normal = thin ? new THREE.LineBasicMaterial({ vertexColors: THREE.VertexColors }) : beadMaterial(THREE);
                    highlight = thin ? normal : beadMaterial(THREE, true);
                    layers.forEach((layer, index) => {
                        const mesh = layerMesh(THREE, layer, colors, normal, thin, mirrored);
                        mesh.name = 'layer#' + (index + 1);
                        mesh.userData = { layerZ: layer.z, layerNumber: index + 1,
                            numLines: layer.tools.length * (mirrored ? 2 : 1), filePositions: layer.offsets };
                        group.add(mesh);
                    });
                    if (layers.length && !thin && !mirrored) {
                        shadow = contactShadow(THREE, layers[0], group.children[0].geometry.boundingBox);
                        if (shadow) scene.add(shadow);
                    }
                    $("#bb-play-btn").prop("disabled", false);
                    lastLayer = undefined;
                    currentLayerNumber = layers.length;
                    $("#myslider-vertical").slider("setMax", layers.length);
                    $("#myslider-vertical").slider("setValue", layers.length, false, true);
                    $("#myslider .slider-handle").text(layers.length);
                    resetCamera();
                } catch (error) {
                    if (signal.aborted) return;
                    clearPreview();
                    $("#bb-load-error").prop("hidden", false);
                    console.error('Unable to render G-code', error);
                }
            };
        }

        //todo move to new file or remove.
        function updateDimensions(bsize) {

            if (dimensionsGroup === undefined) {
                dimensionsGroup = new THREE.Group();
                dimensionsGroup.name = 'dimensions';
                scene.add(dimensionsGroup);
            }

            var fontLoader = new THREE.FontLoader();
            fontLoader.load('plugin/prettygcode/static/js/helvetiker_bold.typeface.json', function (font) {
                var xMid, text;
                var color = 0x006699;
                var matDark = new THREE.LineBasicMaterial({
                    color: color,
                    side: THREE.DoubleSide
                });
                var matLite = new THREE.MeshBasicMaterial({
                    color: color,
                    transparent: true,
                    opacity: 0.8,
                    side: THREE.DoubleSide
                });
                var center = new THREE.Vector3(0, 0, 0);
                sceneBounds.getCenter(center);
                //console.log(["center",center]);
                //clear out any old lines
                for (var i = dimensionsGroup.children.length - 1; i >= 0; i--) {
                    dimensionsGroup.remove(dimensionsGroup.children[i]);
                }
                var textHeight = 3;
                var textZ = 0.2;
                var message = bsize.x.toFixed(2) + " MM";
                var shapes = font.generateShapes(message, textHeight);
                var geometry = new THREE.ShapeBufferGeometry(shapes);
                geometry.computeBoundingBox();
                xMid = -0.5 * (geometry.boundingBox.max.x - geometry.boundingBox.min.x);
                geometry.translate(xMid, 0, 0);
                // make shape ( N.B. edge view not visible )
                text = new THREE.Mesh(geometry, matLite);
                text.position.set(center.x, sceneBounds.min.y - (textHeight * 2), textZ);
                dimensionsGroup.add(text);
                var lineMat = new THREE.LineMaterial({
                    linewidth: 6,
                    color: color
                });
                lineMat.resolution.set(gcodeWid, gcodeHei);
                var lineGeo = new THREE.LineGeometry();
                var lineVerts = [
                    sceneBounds.min.x, sceneBounds.min.y - (textHeight * 0.8), textZ,
                    sceneBounds.max.x, sceneBounds.min.y - (textHeight * 0.8), textZ,
                    sceneBounds.min.x, sceneBounds.min.y - 1, textZ,
                    sceneBounds.min.x, sceneBounds.min.y - (textHeight * 1.2), textZ,
                    sceneBounds.max.x, sceneBounds.min.y - 1, textZ,
                    sceneBounds.max.x, sceneBounds.min.y - (textHeight * 1.2), textZ,
                ];
                lineGeo.setPositions(lineVerts);
                var line = new THREE.Line2(lineGeo, lineMat);
                dimensionsGroup.add(line);
                var textHeight = 3;
                var message = bsize.y.toFixed(2) + " MM";
                var shapes = font.generateShapes(message, textHeight);
                var geometry = new THREE.ShapeBufferGeometry(shapes);
                geometry.computeBoundingBox();
                xMid = -0.5 * (geometry.boundingBox.max.x - geometry.boundingBox.min.x);
                geometry.translate(xMid, 0, 0);
                geometry.rotateZ(Math.PI / 2);
                // make shape ( N.B. edge view not visible )
                text = new THREE.Mesh(geometry, matLite);
                text.position.set(sceneBounds.max.x + (textHeight * 2), center.y, textZ);
                dimensionsGroup.add(text);
                var lineGeo = new THREE.LineGeometry();
                var lineVerts = [
                    sceneBounds.max.x + (textHeight * 0.8), sceneBounds.min.y, textZ,
                    sceneBounds.max.x + (textHeight * 0.8), sceneBounds.max.y, textZ,
                    sceneBounds.max.x + 1, sceneBounds.min.y, textZ,
                    sceneBounds.max.x + (textHeight * 1.2), sceneBounds.min.y, textZ,
                    sceneBounds.max.x + 1, sceneBounds.max.y, textZ,
                    sceneBounds.max.x + (textHeight * 1.2), sceneBounds.max.y, textZ,
                ];
                lineGeo.setPositions(lineVerts);
                var line = new THREE.Line2(lineGeo, lineMat);
                dimensionsGroup.add(line);
                var textHeight = 3;
                var message = bsize.z.toFixed(2) + " MM";
                var shapes = font.generateShapes(message, textHeight);
                var geometry = new THREE.ShapeBufferGeometry(shapes);
                geometry.computeBoundingBox();
                xMid = 0; // - 0.5 * ( geometry.boundingBox.max.x - geometry.boundingBox.min.x );
                geometry.translate(xMid, 0, 0);
                geometry.rotateX(Math.PI / 2);
                // make shape ( N.B. edge view not visible )
                text = new THREE.Mesh(geometry, matLite);
                text.position.set(sceneBounds.max.x + (textHeight * 1), sceneBounds.max.y, center.z);
                dimensionsGroup.add(text);
                var lineGeo = new THREE.LineGeometry();
                var lineVerts = [
                    sceneBounds.max.x + (textHeight * 0.8), sceneBounds.max.y + (textHeight * 0.8), 0,
                    sceneBounds.max.x + (textHeight * 0.8), sceneBounds.max.y + (textHeight * 0.8), bsize.z,
                ];
                lineGeo.setPositions(lineVerts);
                var line = new THREE.Line2(lineGeo, lineMat);
                dimensionsGroup.add(line);
            });
        }

        function resizeCanvasToDisplaySize() {
            const canvas = renderer.domElement;
            // look up the size the canvas is being displayed
            const width = canvas.clientWidth;
            const height = canvas.clientHeight;

            // adjust displayBuffer size to match
            if (!width || !height) return false;
            const ratio = pixelRatioForSize(width, height);
            if (gcodeWid !== width || gcodeHei !== height || renderer.getPixelRatio() !== ratio) {
                if (renderer.getPixelRatio() !== ratio) renderer.setPixelRatio(ratio);
                // you must pass false here or three.js sadly fights the browser
                renderer.setSize(width, height, false);
                camera.aspect = width / height;
                camera.updateProjectionMatrix();
                gcodeWid = width;
                gcodeHei = height;
                cameraControls.setViewport(0, 0, width, height);
                return true;//update needed. 
            }
            return false;//no update needed
        }

        function initThree() {
            renderer = new THREE.WebGLRenderer({ canvas: document.getElementById("mycanvas"), antialias: pgSettings.antialias });

            //renderer2 = new THREE.WebGLRenderer({ canvas: document.getElementById("pipcanvas") });
            //todo. is this right?
            //renderer2.setPixelRatio(window.devicePixelRatio*3.0);


            //todo allow save/pos camera at start.
            camera = new THREE.PerspectiveCamera(38, 2, 0.1, 10000);
            camera.up.set(0, 0, 1);
            camera.position.set(bedVolume.width, 0, bedVolume.width * 0.6);

            CameraControls.install({ THREE: THREE });
            clock = new THREE.Clock();

            var canvas = $("#mycanvas");
            cameraControls = new CameraControls(camera, canvas[0]);

            //todo handle other than lowerleft
            resetCamera();

            lightBackground = 0xe7ebef;
            darkBackground = 0x171b22;

            //for debugging
            window.myCameraControls = cameraControls;

            //scene
            scene = new THREE.Scene();
            if (pgSettings.darkMode) {
                scene.background = new THREE.Color(darkBackground);
            } else {
                scene.background = new THREE.Color(lightBackground);
            }

            //for debugging
            window.myScene = scene;

            //add a light. might not be needed.
            var light = new THREE.PointLight(0xffffff);
            light.position.set(0, 0, -bedVolume.height);
            scene.add(light);

            // light = new THREE.PointLight(0xffffff);
            // light.position.set(bedVolume.width/2, bedVolume.depth/2,bedVolume.height);
            // scene.add(light);

            cameraLight = new THREE.PointLight(0xffffff);
            cameraLight.position.copy(camera.position);
            scene.add(cameraLight);

            // light = new THREE.AmbientLight( 0xffffff ); // soft white light
            // scene.add( light );

            // light = new THREE.PointLight(0xffffff);
            // light.position.copy(camera.position);
            // scene.add(light);


            //Semi-transparent plane to represent the bed. 
            updateGridMesh();

            cubeCamera = new THREE.CubeCamera(1, 100000, 128);
            cubeCamera.position.set(bedVolume.width / 2, bedVolume.depth / 2, 10);
            scene.add(cubeCamera);
            cubeCamera.update(renderer, scene);

            var syncSavedZ = 0;
            var cameraIdleTime = 0;
            var firstFrame = true;                 /*possible bug fix. this might not be needed.*/

            function animate() {

                const delta = clock.getDelta();

                var needRender = false;

                /*possible bug fix. this might not be needed.*/
                if (firstFrame) {
                    needRender = true;
                    firstFrame = false;
                }

                if (printHeadSim) {
                    printHeadSim.updatePosition(delta);
                }
                if (curPrinterState &&
                    (curPrinterState.flags.printing || curPrinterState.flags.paused) &&
                    pgSettings.syncToProgress && (!forceNoSync)) {
                    if (nozzleModel && printHeadSim) {
                        var curState = printHeadSim.getCurPosition();
                        nozzleModel.position.copy(curState.position);
                        needRender = true;
                    }
                    if (gcodeProxy) {
                        var calculatedLayer = gcodeProxy.syncGcodeObjToFilePos(curPrintFilePos);
                        $("#myslider-vertical").slider('setValue', calculatedLayer, false, true);
                        $("#myslider .slider-handle").text(calculatedLayer);

                        needRender = true;
                        //    gcodeProxy.syncGcodeObjTo(curState.layerZ,curState.lineNumber-1/*-window.fudge*/);//todo. figure out why *2 is needed.
                    }
                } else {
                    if (nozzleModel && nozzleModel.position.lengthSq()) {
                        nozzleModel.position.set(0, 0, 0);//todo. hide instead/also?
                        needRender = true;
                    }

                    if (gcodeProxy) {
                        if (gcodeProxy.syncGcodeObjToLayer(currentLayerNumber)) {
                            needRender = true;
                            //console.log("GCode Proxy needs update");
                        }
                    }

                }

                //show or hide nozzle based on settings.
                if (nozzleModel && nozzleModel.visible != pgSettings.showNozzle) {
                    nozzleModel.visible = pgSettings.showNozzle;
                    needRender = true;
                }

                cameraControls.dollyToCursor = true;//todo. needed every frame?
                const updated = cameraControls.update(delta);//handle mouse/keyboard etc.
                if (updated)//did user move the camera?
                {
                    cameraIdleTime = 0;
                    needRender = true;
                }
                else {
                    cameraIdleTime += delta;
                    if (pgSettings.orbitWhenIdle && cameraIdleTime > 5) {
                        cameraControls.rotate(delta / 5.0, 0, false);//auto orbit camera a bit.
                        cameraControls.update(delta);//force update so it wont look like manual move next frame.
                        needRender = true;
                    }
                }

                if (cameraLight) {
                    cameraLight.position.copy(camera.position);
                }

                if (resizeCanvasToDisplaySize())
                    needRender = true;

                if (needRender) {
                    // //do real time reflections. Probably overkill. Certianly overkill.
                    // if(pgSettings.reflections && cubeCamera && nozzleModel)
                    // {
                    //     cubeCamera.position.copy( nozzleModel.position );
                    //     cubeCamera.position.z=cubeCamera.position.z+10;
                    //     nozzleModel.visible=false;
                    //     cubeCamera.update( renderer, scene );
                    //     nozzleModel.visible=true;
                    // }

                    renderer.render(scene, camera);
                } else {
                    //console.log("idle");
                }

                //renderer2.render(scene, camera);
                requestAnimationFrame(animate);
            }

            animate();
        }

        function resetCamera() {

            if (!cameraControls)//Make sure controls exist. 
                return;

            var toolpathBounds = new THREE.Box3();
            if (gcodeProxy) {
                var toolpath = gcodeProxy.getObject();
                toolpath.updateMatrixWorld(true);
                toolpath.traverse(function (object) {
                    if (!object.geometry) return;
                    // Instanced beads have precomputed toolpath bounds.
                    if (!object.geometry.boundingBox) object.geometry.computeBoundingBox();
                    if (object.geometry.boundingBox) {
                        toolpathBounds.union(object.geometry.boundingBox.clone().applyMatrix4(object.matrixWorld));
                    }
                });
            }
            if (!toolpathBounds.isEmpty()) {
                resizeCanvasToDisplaySize();
                var sphere = toolpathBounds.getBoundingSphere(new THREE.Sphere());
                var halfFov = THREE.Math.degToRad(camera.getEffectiveFOV()) / 2;
                var horizontalHalfFov = Math.atan(Math.tan(halfFov) * camera.aspect);
                // A bounding sphere fits at any orbit angle, including this Z-up view.
                var distance = sphere.radius / Math.sin(Math.min(halfFov, horizontalHalfFov));
                if (Number.isFinite(distance) && distance > 0) {
                    cameraControls.setTarget(sphere.center.x, sphere.center.y, sphere.center.z, false);
                    cameraControls.dollyTo(distance, false);
                    return;
                }
            }

            if (bedVolume.origin == "lowerleft")
                cameraControls.setTarget(bedVolume.width / 2, bedVolume.depth / 2, 0, false);
            else
                cameraControls.setTarget(0, 0, 0, false);
        }
        self.resetCamera = resetCamera;

        function updateGridMesh() {
            //console.log("updateGridMesh");
            console.log(arguments.callee.name);

            if (!scene)//scene loaded yet?
                return;

            var existingPlane = scene.getObjectByName("plane");
            if (existingPlane)
                scene.remove(existingPlane);
            var existingGrid = scene.getObjectByName("grid");
            if (existingGrid)
                scene.remove(existingGrid);

            console.log([existingPlane, existingGrid]);

            var planeGeometry = new THREE.PlaneGeometry(bedVolume.width, bedVolume.depth);
            var planeMaterial = new THREE.MeshBasicMaterial({
                color: 0x909090,
                side: THREE.DoubleSide,
                transparent: true,
                opacity: 0.2,
            });
            var plane = new THREE.Mesh(planeGeometry, planeMaterial);
            plane.name = "plane";
            //todo handle other than lowerleft
            if (bedVolume.origin == "lowerleft")
                plane.position.set(bedVolume.width / 2, bedVolume.depth / 2, -0.1);
            //plane.quaternion.setFromEuler(new THREE.Euler(- Math.PI / 2, 0, 0));
            scene.add(plane);
            //make bed sized grid. 
            var grid = new THREE.GridHelper(bedVolume.width, bedVolume.width / 10, 0x000000, 0x888888);
            grid.name = "grid";
            //todo handle other than lowerleft
            if (bedVolume.origin == "lowerleft")
                grid.position.set(bedVolume.width / 2, bedVolume.depth / 2, 0);
            //if (pgSettings.transparency){
            grid.material.opacity = 0.22;
            grid.material.transparent = true;
            grid.quaternion.setFromEuler(new THREE.Euler(-Math.PI / 2, 0, 0));
            scene.add(grid);
        }
    }

    OCTOPRINT_VIEWMODELS.push({
        construct: PrettyGCodeViewModel,
        dependencies: ["settingsViewModel", "loginStateViewModel", "printerProfilesViewModel", "controlViewModel"],
        elements: ["#tab_plugin_prettygcode"]
    });


});



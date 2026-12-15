// The game's sound goes through an AudioWorklet. SDL's Emscripten audio makes a ScriptProcessorNode
// (deprecated, and run by the page's own thread, so a long turn of the game breaks the sound); this
// script, loaded before the engine, gives it a node with the same few members (`onaudioprocess`,
// `connect`, `disconnect`) that is an AudioWorkletNode. The engine has no threads here, so SDL still
// mixes on the page's thread, a block when the worklet asks for one, and sends it over; the worklet
// plays the blocks it has even while the page is busy, and plays silence when it has none.
// `window.rustyzooAudio` is for the tests: the context, and the highest sample played so far.
(() => {
  const proto = (window.AudioContext || window.webkitAudioContext)?.prototype;
  if (!proto?.createScriptProcessor || typeof AudioWorkletNode === 'undefined') return;
  const original = proto.createScriptProcessor;
  const stats = (window.rustyzooAudio = { context: null, peak: 0 });

  // The processor, which runs in the audio thread. `want` is the frames it keeps queued.
  function processor() {
    registerProcessor('rustyzoo-out', class extends AudioWorkletProcessor {
      constructor(options) {
        super();
        this.want = options.processorOptions.want;
        this.blocks = [];
        this.frames = 0; // queued, counted from the start of the first block
        this.at = 0; // where the first block is read from
        this.asked = false;
        this.peak = 0;
        this.port.onmessage = (e) => {
          this.blocks.push(e.data);
          this.frames += e.data[0].length;
          this.asked = false;
        };
      }

      process(_, [out]) {
        let done = 0;
        while (done < out[0].length && this.blocks.length) {
          const block = this.blocks[0];
          const n = Math.min(out[0].length - done, block[0].length - this.at);
          out.forEach((channel, c) => {
            const part = block[c].subarray(this.at, this.at + n);
            channel.set(part, done);
            for (const s of part) this.peak = Math.max(this.peak, Math.abs(s));
          });
          done += n;
          this.at += n;
          this.frames -= n;
          if (this.at == block[0].length) {
            this.blocks.shift();
            this.at = 0;
          }
        }
        if (!this.asked && this.frames < this.want) {
          this.asked = true;
          this.port.postMessage(this.peak);
          this.peak = 0;
        }
        return true;
      }
    });
  }
  const url = URL.createObjectURL(new Blob([`(${processor})()`], { type: 'text/javascript' }));

  class Output {
    constructor(context, size, channels) {
      this.context = context;
      this.size = size;
      this.channels = channels;
      this.destination = null;
      this.node = null;
      this.onaudioprocess = null;
      stats.context = context;
      // The first gesture lets the sound start (the autoplay policy).
      const resume = () => context.resume().then(() => {
        if (context.state == 'running') for (const t of types) removeEventListener(t, resume, true);
      }, () => {});
      const types = ['pointerdown', 'keydown', 'touchend'];
      for (const t of types) addEventListener(t, resume, true);
      context.audioWorklet.addModule(url).then(() => {
        if (this.closed) return;
        this.node = new AudioWorkletNode(context, 'rustyzoo-out', {
          numberOfInputs: 0,
          outputChannelCount: [channels],
          processorOptions: { want: 2 * size },
        });
        this.node.port.onmessage = (e) => this.give(e.data);
        if (this.destination) this.node.connect(this.destination);
      }).catch((e) => {
        // Without a worklet (a page that is not a secure context) the sound is the old node's.
        console.warn(`audio worklet: ${e}; using a script processor`);
        const node = original.call(context, size, 0, channels);
        node.onaudioprocess = (event) => this.onaudioprocess?.(event);
        if (this.destination) node.connect(this.destination);
      });
    }

    // Asks the engine for a block (as SDL's callback fills a script processor's buffer) and sends it.
    give(peak) {
      stats.peak = Math.max(stats.peak, peak);
      if (this.closed) return;
      const data = Array.from({ length: this.channels }, () => new Float32Array(this.size));
      // Silence while SDL has not set its callback, so that the worklet goes on asking.
      this.onaudioprocess?.({
        outputBuffer: {
          numberOfChannels: this.channels,
          length: this.size,
          sampleRate: this.context.sampleRate,
          getChannelData: (c) => data[c],
        },
      });
      this.node.port.postMessage(data, data.map((d) => d.buffer));
    }

    connect(destination) {
      this.destination = destination;
      this.node?.connect(destination);
    }

    disconnect() {
      this.closed = true;
      this.node?.disconnect();
      this.node?.port.close();
    }
  }

  proto.createScriptProcessor = function (size, inputs, outputs) {
    // The recording node, and a context that has no worklet, are the browser's.
    if (inputs > 0 || !this.audioWorklet) return original.call(this, size, inputs, outputs);
    return new Output(this, size, outputs);
  };
})();

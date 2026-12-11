// [LAYER: UI]
import { useEffect, useRef, useState, type CSSProperties, type FormEvent } from "react";
import { Link, useNavigate } from "react-router-dom";
import {
  ArrowRight,
  ArrowUp,
  Bookmark,
  Camera,
  Frame,
  Heart,
  History,
  Lock,
  MountainSnow,
  Palette,
  Pin,
  SunMedium,
  SwatchBook,
  User,
} from "lucide-react";
import "./landing.css";

/* ------------------------------------------------------------------ */
/* Demonstration content (illustrative results, not live data)         */
/* ------------------------------------------------------------------ */

type WallId = "garden" | "lighthouse" | "koi" | "alley" | "observatory" | "papercut" | "cathedral";

const WALL: { id: WallId; src: string; alt: string }[] = [
  {
    id: "lighthouse",
    src: "/landing/find-lighthouse.webp",
    alt: "A lone lighthouse on cliffs in morning fog, painted in soft pastels",
  },
  {
    id: "garden",
    src: "/landing/hero.webp",
    alt: "A crimson doorway opening onto a moonlit garden of ivory blossoms",
  },
  {
    id: "koi",
    src: "/landing/find-koi.webp",
    alt: "Koi circling a pond beneath falling cherry blossoms, in ink wash",
  },
  {
    id: "alley",
    src: "/landing/find-alley.webp",
    alt: "A rain-soaked alley glowing with amber lanterns at night",
  },
  {
    id: "observatory",
    src: "/landing/find-observatory.webp",
    alt: "A desert observatory dome beneath the Milky Way",
  },
  {
    id: "papercut",
    src: "/landing/find-papercut.webp",
    alt: "Layered paper-cut mountains at dusk in apricot and plum",
  },
  {
    id: "cathedral",
    src: "/landing/find-cathedral.webp",
    alt: "Sunlight falling through an underwater cathedral with drifting fish",
  },
];

const IDEAS = [
  "a lighthouse lost in morning fog",
  "warm lanterns on a rainy night street",
  "blossoms drifting over a quiet pond",
  "a moonlit garden beyond a crimson doorway",
];

// Words each demonstration scene responds to; the hero uses these to show the
// visitor's own words taking shape on the wall.
const SCENE_WORDS: Record<WallId, string[]> = {
  lighthouse: ["lighthouse", "fog", "foggy", "mist", "misty", "sea", "coast", "cliff", "cliffs", "morning", "dawn", "lonely", "lost", "waves", "storm"],
  garden: ["garden", "moon", "moonlit", "moonlight", "door", "doorway", "crimson", "red", "gold", "ivory", "flowers", "secret", "gate", "arch", "roses"],
  koi: ["koi", "fish", "pond", "water", "blossom", "blossoms", "cherry", "sakura", "quiet", "calm", "petals", "drifting", "zen", "spring", "ink"],
  alley: ["rain", "rainy", "street", "alley", "lantern", "lanterns", "night", "city", "neon", "wet", "warm", "amber", "town", "puddles", "cobblestone"],
  observatory: ["stars", "star", "starry", "galaxy", "milky", "sky", "space", "desert", "telescope", "cosmos", "observatory", "dome", "universe", "astronomy"],
  papercut: ["mountain", "mountains", "paper", "dusk", "sunset", "layers", "layered", "hills", "peach", "pink", "plum", "valley", "sun", "papercut"],
  cathedral: ["underwater", "ocean", "cathedral", "church", "rays", "sunlight", "sunken", "ruins", "gothic", "deep", "temple", "submerged", "light", "beams"],
};

function shapeWall(idea: string) {
  const tokens = new Set(idea.toLowerCase().match(/[a-z]+/g) ?? []);
  const scored = WALL.map((w, i) => {
    const words = SCENE_WORDS[w.id].filter((t) => tokens.has(t));
    return { id: w.id, words, score: words.length * 10 - i * 0.01 };
  }).sort((a, b) => b.score - a.score);
  return {
    rankOf: (id: WallId) => scored.findIndex((s) => s.id === id),
    wordsOf: (id: WallId) => scored.find((s) => s.id === id)?.words ?? [],
    landed: scored[0].words.length > 0,
  };
}

type LayerKey = "subject" | "environment" | "light" | "style" | "camera" | "format";

const LAYER_META: { key: LayerKey; label: string; Icon: typeof User }[] = [
  { key: "subject", label: "Subject", Icon: User },
  { key: "environment", label: "Setting", Icon: MountainSnow },
  { key: "light", label: "Light & mood", Icon: SunMedium },
  { key: "style", label: "Style & medium", Icon: Palette },
  { key: "camera", label: "Camera", Icon: Camera },
  { key: "format", label: "Shape", Icon: Frame },
];

const BASE_LAYERS: Record<LayerKey, string> = {
  subject: "Crimson arched doorway",
  environment: "Garden of ivory blossoms",
  light: "Moonlight with a gold glow",
  style: "Oil paint, gold & ivory",
  camera: "Wide and centered",
  format: "Landscape",
};

const STEPS: {
  you: string;
  intent: string;
  reply: string;
  src: string;
  alt: string;
  changed: LayerKey[];
  layers: Record<LayerKey, string>;
}[] = [
  {
    you: "A moonlit garden beyond a crimson doorway, painted in gold and ivory.",
    intent: "You set the scene",
    reply: "Here’s your scene. Every part of it is now yours to direct, just by saying so.",
    src: "/landing/hero.webp",
    alt: "A crimson doorway opening onto a moonlit garden, painted in oil",
    changed: ["subject", "environment", "light", "style", "camera", "format"],
    layers: BASE_LAYERS,
  },
  {
    you: "Make it sunrise instead.",
    intent: "You changed the light",
    reply: "Your doorway and garden stay just as you made them. Only the light moves: early sunrise, peach sky, soft mist.",
    src: "/landing/refine-dawn.webp",
    alt: "The same doorway and garden, now lit by a warm golden sunrise",
    changed: ["light"],
    layers: { ...BASE_LAYERS, light: "Golden sunrise, soft mist" },
  },
  {
    you: "Love it. Now try it in ink and watercolor.",
    intent: "You chose a new medium",
    reply: "Same scene, same sunrise, painted in a new hand: loose ink and watercolor on textured paper.",
    src: "/landing/refine-ink.webp",
    alt: "The sunrise garden scene repainted in loose ink and watercolor",
    changed: ["style"],
    layers: { ...BASE_LAYERS, light: "Golden sunrise, soft mist", style: "Ink & watercolor on paper" },
  },
  {
    you: "Bring the camera closer, right through the door.",
    intent: "You moved the camera",
    reply: "Stepping in until the garden fills the frame. Everything else stays exactly as you left it.",
    src: "/landing/refine-close.webp",
    alt: "A close view through the doorway, the watercolor garden filling the frame",
    changed: ["camera"],
    layers: {
      ...BASE_LAYERS,
      light: "Golden sunrise, soft mist",
      style: "Ink & watercolor on paper",
      camera: "Close, through the doorway",
    },
  },
];

const LIBRARY = [
  { id: "fox", src: "/landing/find-fox.webp", alt: "A red fox in a snowy birch forest, gouache" },
  { id: "still", src: "/landing/find-stilllife.webp", alt: "Peaches, figs and a brass vase in a dark oil still life" },
  { id: "close", src: "/landing/refine-close.webp", alt: "Watercolor garden seen through a crimson doorway" },
  { id: "obs", src: "/landing/find-observatory.webp", alt: "Observatory dome under the Milky Way" },
  { id: "paper", src: "/landing/find-papercut.webp", alt: "Paper-cut mountains at dusk" },
  { id: "koi", src: "/landing/find-koi.webp", alt: "Koi pond with cherry blossoms in ink" },
];

/* ------------------------------------------------------------------ */
/* Hooks                                                               */
/* ------------------------------------------------------------------ */

function usePrefersReducedMotion() {
  const [reduced, setReduced] = useState(
    () => typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches,
  );
  useEffect(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    const onChange = () => setReduced(mq.matches);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);
  return reduced;
}

function useInView<T extends Element>(threshold = 0.35) {
  const ref = useRef<T | null>(null);
  const [inView, setInView] = useState(false);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const io = new IntersectionObserver(([entry]) => setInView(entry.isIntersecting), { threshold });
    io.observe(el);
    return () => io.disconnect();
  }, [threshold]);
  return [ref, inView] as const;
}

/* ------------------------------------------------------------------ */
/* Sections                                                            */
/* ------------------------------------------------------------------ */

function Hero() {
  const reduced = usePrefersReducedMotion();
  const navigate = useNavigate();
  const [ideaIndex, setIdeaIndex] = useState(0);
  const [typed, setTyped] = useState(reduced ? IDEAS[0].length : 0);
  const [autoplay, setAutoplay] = useState(true);
  const [ownIdea, setOwnIdea] = useState<string | null>(null);
  const [heroRef, heroInView] = useInView<HTMLElement>(0.2);

  const target = IDEAS[ideaIndex];
  const idea = ownIdea ?? target.slice(0, typed);
  const wall = shapeWall(idea);
  const typingDone = ownIdea !== null || typed >= target.length;
  // Images come into focus as the idea is written, and fully once its words land.
  const focus =
    ownIdea !== null
      ? wall.landed
        ? 1
        : Math.min(0.5, ownIdea.trim().length / 40)
      : wall.landed && typingDone
        ? 1
        : Math.min(0.6, typed / target.length);
  const settled = focus === 1;

  // Write the active example idea, one character at a time.
  useEffect(() => {
    if (ownIdea !== null) return;
    if (reduced) {
      setTyped(target.length);
      return;
    }
    if (typed >= target.length) return;
    const t = window.setTimeout(() => setTyped((n) => n + 1), 38);
    return () => window.clearTimeout(t);
  }, [typed, target.length, reduced, ownIdea]);

  // Cycle through example ideas until the visitor takes over.
  useEffect(() => {
    if (!autoplay || ownIdea !== null || !typingDone || !heroInView || reduced) return;
    const t = window.setTimeout(() => {
      setIdeaIndex((i) => (i + 1) % IDEAS.length);
      setTyped(0);
    }, 4200);
    return () => window.clearTimeout(t);
  }, [autoplay, ownIdea, typingDone, heroInView, reduced]);

  const choose = (i: number) => {
    setAutoplay(false);
    setOwnIdea(null);
    setIdeaIndex(i);
    setTyped(reduced ? IDEAS[i].length : 0);
  };

  const takeOver = () => {
    if (ownIdea === null) {
      setAutoplay(false);
      setOwnIdea(target.slice(0, typed));
    }
  };

  const begin = (e: FormEvent) => {
    e.preventDefault();
    const q = idea.trim();
    navigate(q ? `/create?prompt=${encodeURIComponent(q)}` : "/create");
  };

  const lead = WALL.find((w) => wall.rankOf(w.id) === 0)!;

  return (
    <section ref={heroRef} className="lp-hero" aria-labelledby="lp-hero-title">
      <div className="lp-hero-copy">
        <h1 id="lp-hero-title" className="lp-display">
          Say what you see. Watch it come alive.
        </h1>
        <p className="lp-lede">
          You bring the idea; Nova Studio helps you see it. Write the scene in your head, watch it come into focus,
          then direct its light, its brushwork and its framing until it is unmistakably yours.
        </p>

        <form className="lp-ideabar" onSubmit={begin}>
          <label htmlFor="lp-hero-idea" className="sr-only">
            Describe a scene you can picture
          </label>
          <input
            id="lp-hero-idea"
            value={idea}
            onFocus={takeOver}
            onPointerDown={takeOver}
            onChange={(e) => {
              setAutoplay(false);
              setOwnIdea(e.target.value);
            }}
            placeholder="Describe a scene you can picture…"
            autoComplete="off"
            spellCheck={false}
          />
          <button type="submit" aria-label="Bring this scene to life in the studio">
            <ArrowRight aria-hidden="true" />
          </button>
        </form>
        <div className="lp-chips" role="group" aria-label="Borrow an idea to start">
          {IDEAS.map((text, i) => (
            <button
              key={text}
              type="button"
              className="lp-chip"
              aria-pressed={ownIdea === null && i === ideaIndex}
              onClick={() => choose(i)}
            >
              {text}
            </button>
          ))}
        </div>

        <div className="lp-actions">
          <Link to="/create" className="lp-btn lp-btn-primary" data-primary-action>
            Start your first scene
            <ArrowRight aria-hidden="true" />
          </Link>
          <a href="#imagine" className="lp-btn lp-btn-ghost">
            See how it works
          </a>
        </div>
      </div>

      <div
        className={settled ? "lp-wall is-settled" : "lp-wall"}
        style={{ "--focus": focus } as CSSProperties}
        aria-label="Your idea taking shape"
      >
        {WALL.map((w) => {
          const rank = wall.rankOf(w.id);
          const words = wall.wordsOf(w.id);
          const isLead = settled && w.id === lead.id;
          return (
            <figure
              key={w.id}
              className={`lp-tile lp-tile-${w.id}${isLead ? " is-lead" : ""}${settled && words.length === 0 ? " is-quiet" : ""}`}
              style={{ "--rank": rank } as CSSProperties}
            >
              <img src={w.src} alt={w.alt} loading="eager" decoding="async" />
              {settled && words.length > 0 ? (
                <figcaption className="lp-shaped">
                  {isLead ? <span className="lp-shaped-lead">Your scene</span> : null}
                  {words.slice(0, 3).map((word) => (
                    <span key={word} className="lp-shaped-word">
                      {word}
                    </span>
                  ))}
                </figcaption>
              ) : null}
            </figure>
          );
        })}
      </div>
    </section>
  );
}

const IMAGINE_WORDS: { text: string; brought?: string }[] = [
  { text: "foggy", brought: "a soft, veiled light" },
  { text: " " },
  { text: "cliffs", brought: "a rugged edge above the sea" },
  { text: " at " },
  { text: "first light", brought: "a peach dawn sky" },
  { text: ", soft and " },
  { text: "lonely", brought: "one tower, and room to breathe" },
];

function Imagine() {
  const [focus, setFocus] = useState<string | null>(null);
  return (
    <section id="imagine" className="lp-section lp-discover" aria-labelledby="lp-imagine-title">
      <div className="lp-discover-head">
        <h2 id="lp-imagine-title" className="lp-h2">
          Every word is a brushstroke.
        </h2>
        <p className="lp-body">
          You don’t need to draw, and you don’t need special syntax. Describe the scene the way you’d tell a friend
          about a dream: the mood, the light, the place, the feeling. Each word you choose leaves a visible mark on
          the picture.
        </p>
      </div>

      <div className="lp-explain">
        <div className="lp-explain-query">
          <p className="lp-explain-label">You wrote</p>
          <p className="lp-explain-sentence">
            {IMAGINE_WORDS.map((w, i) =>
              w.brought ? (
                <button
                  key={i}
                  type="button"
                  className={focus === w.text ? "lp-hit is-on" : "lp-hit"}
                  onMouseEnter={() => setFocus(w.text)}
                  onMouseLeave={() => setFocus(null)}
                  onFocus={() => setFocus(w.text)}
                  onBlur={() => setFocus(null)}
                >
                  {w.text}
                </button>
              ) : (
                <span key={i}>{w.text}</span>
              ),
            )}
          </p>
          <dl className="lp-brought" aria-label="What your words brought into the scene">
            {IMAGINE_WORDS.filter((w) => w.brought).map((w) => (
              <div key={w.text} className={focus === w.text ? "is-on" : undefined}>
                <dt>{w.text}</dt>
                <dd>{w.brought}</dd>
              </div>
            ))}
          </dl>
        </div>

        <figure className="lp-explain-result">
          <img
            src="/landing/find-lighthouse.webp"
            alt="A lone lighthouse on cliffs in morning fog"
            loading="lazy"
            decoding="async"
          />
          <figcaption>
            <span className="lp-explain-pct">Your scene, first take</span>
          </figcaption>
        </figure>
      </div>

      <dl className="lp-principles">
        <div>
          <dt>Speak like an artist.</dt>
          <dd>Talk about feeling, not settings. “Lonely” is a perfectly good instruction.</dd>
        </div>
        <div>
          <dt>See your words at work.</dt>
          <dd>Watch each choice show up in the picture, and your instincts sharpen with every scene.</dd>
        </div>
        <div>
          <dt>Welcome the surprise.</dt>
          <dd>The first take is a sketch, not a verdict. Keep what sparks you and steer the rest.</dd>
        </div>
      </dl>

      <figure className="lp-mosaic-wrap">
        <div className="lp-mosaic" aria-hidden="true">
          {[
            "find-stilllife",
            "find-fox",
            "find-cathedral",
            "find-alley",
            "find-papercut",
            "find-koi",
            "find-observatory",
          ].map((n) => (
            <img key={n} src={`/landing/${n}.webp`} alt="" loading="lazy" decoding="async" />
          ))}
        </div>
        <figcaption>Every one of these began as a single sentence.</figcaption>
      </figure>
    </section>
  );
}

function Direct() {
  const reduced = usePrefersReducedMotion();
  const [step, setStep] = useState(0);
  const [autoplay, setAutoplay] = useState(true);
  const [sectionRef, inView] = useInView<HTMLElement>(0.45);

  useEffect(() => {
    if (!autoplay || !inView || reduced) return;
    const t = window.setTimeout(() => setStep((s) => (s + 1) % STEPS.length), 5200);
    return () => window.clearTimeout(t);
  }, [autoplay, inView, reduced, step]);

  const current = STEPS[step];
  const go = (i: number) => {
    setAutoplay(false);
    setStep(i);
  };

  return (
    <section ref={sectionRef} id="direct" className="lp-section lp-shape" aria-labelledby="lp-shape-title">
      <div className="lp-shape-head">
        <h2 id="lp-shape-title" className="lp-h2">
          Direct it like it’s yours. Because it is.
        </h2>
        <p className="lp-body">
          Every scene is built from parts you can talk about: what’s in it, where it is, how it’s lit, how it’s
          painted, where the camera stands. Change one and the rest holds still, so each choice you make builds on
          the last instead of starting over.
        </p>
      </div>

      <div className="lp-stage">
        <ol className="lp-convo" aria-label="Four choices that shape one scene">
          {STEPS.map((s, i) => (
            <li key={s.intent} className={i === step ? "is-active" : i < step ? "is-past" : undefined}>
              <button type="button" onClick={() => go(i)} aria-current={i === step ? "step" : undefined}>
                <span className="lp-convo-intent">{s.intent}</span>
                <span className="lp-convo-you">“{s.you}”</span>
              </button>
              {i === step ? <p className="lp-convo-reply">{s.reply}</p> : null}
            </li>
          ))}
        </ol>

        <div className="lp-canvas">
          <div className="lp-canvas-frame">
            {STEPS.map((s, i) => (
              <img
                key={s.src}
                src={s.src}
                alt={i === step ? s.alt : ""}
                aria-hidden={i === step ? undefined : true}
                className={i === step ? "is-shown" : undefined}
                loading="lazy"
                decoding="async"
              />
            ))}
          </div>
          <ul className="lp-layers" aria-label="Layers of this scene">
            {LAYER_META.map(({ key, label, Icon }) => {
              const changed = step > 0 && current.changed.includes(key);
              const held = step > 0 && !changed;
              return (
                <li key={key} className={changed ? "is-changed" : held ? "is-held" : undefined}>
                  <span className="lp-layer-name">
                    <Icon aria-hidden="true" />
                    {label}
                    {held ? <Lock className="lp-layer-lock" aria-label="kept as you set it" /> : null}
                  </span>
                  <span className="lp-layer-value">{current.layers[key]}</span>
                </li>
              );
            })}
          </ul>
        </div>
      </div>
    </section>
  );
}

function Collect() {
  const [loved, setLoved] = useState<Set<string>>(() => new Set(["close", "paper"]));
  const toggle = (id: string) =>
    setLoved((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  return (
    <section id="collect" className="lp-section lp-keep" aria-labelledby="lp-keep-title">
      <div className="lp-keep-copy">
        <h2 id="lp-keep-title" className="lp-h2">
          Build a body of work.
        </h2>
        <p className="lp-body">
          Everything you make gathers into a collection that looks like you: your taste, your recurring themes,
          your history of ideas. Any piece of it can become the start of your next scene.
        </p>
        <ul className="lp-keep-list">
          <li>
            <Heart aria-hidden="true" />
            <div>
              <strong>Your favorites</strong>
              <span>Heart the scenes that feel most like you.</span>
            </div>
          </li>
          <li>
            <Pin aria-hidden="true" />
            <div>
              <strong>Build on your best</strong>
              <span>Pin a scene you love and grow the next one from it.</span>
            </div>
          </li>
          <li>
            <Bookmark aria-hidden="true" />
            <div>
              <strong>Your own vocabulary</strong>
              <span>Save the phrases that worked and reach for them anytime.</span>
            </div>
          </li>
          <li>
            <SwatchBook aria-hidden="true" />
            <div>
              <strong>Signature looks</strong>
              <span>Set a medium, an era or a feeling in one tap.</span>
            </div>
          </li>
          <li>
            <History aria-hidden="true" />
            <div>
              <strong>Scenes in progress</strong>
              <span>Every scene waits exactly where you left it.</span>
            </div>
          </li>
        </ul>
      </div>

      <div className="lp-shelf">
        {LIBRARY.map((item) => {
          const on = loved.has(item.id);
          return (
            <figure key={item.id} className="lp-shelf-item">
              <img src={item.src} alt={item.alt} loading="lazy" decoding="async" />
              <button
                type="button"
                className={on ? "lp-heart is-on" : "lp-heart"}
                aria-pressed={on}
                aria-label={on ? "Remove from favorites" : "Add to favorites"}
                onClick={() => toggle(item.id)}
              >
                <Heart aria-hidden="true" />
              </button>
            </figure>
          );
        })}
      </div>
    </section>
  );
}

function Close() {
  const navigate = useNavigate();
  const [idea, setIdea] = useState("");
  const submit = (e: FormEvent) => {
    e.preventDefault();
    const q = idea.trim();
    navigate(q ? `/create?prompt=${encodeURIComponent(q)}` : "/create");
  };
  return (
    <section className="lp-close" aria-labelledby="lp-close-title">
      <h2 id="lp-close-title" className="lp-close-title">
        What will you imagine first?
      </h2>
      <form className="lp-close-form" onSubmit={submit}>
        <label htmlFor="lp-idea" className="sr-only">
          Describe a scene only you can picture
        </label>
        <input
          id="lp-idea"
          value={idea}
          onChange={(e) => setIdea(e.target.value)}
          placeholder="A scene only you can picture…"
          autoComplete="off"
        />
        <button type="submit">
          Bring it to life
          <ArrowRight aria-hidden="true" />
        </button>
      </form>
    </section>
  );
}

/* ------------------------------------------------------------------ */
/* Page                                                                */
/* ------------------------------------------------------------------ */

function BrandMark() {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true" className="lp-mark">
      <path d="M12 2.5 21 7.5v9L12 21.5 3 16.5v-9z" fill="none" stroke="currentColor" strokeWidth="1.8" />
      <circle cx="12" cy="12" r="3.2" fill="currentColor" />
    </svg>
  );
}

export function LandingPage() {
  useEffect(() => {
    const previous = document.title;
    document.title = "Dreambees Nova Studio: say what you see, then make it yours";
    return () => {
      document.title = previous;
    };
  }, []);

  return (
    <div className="lp" id="top">
      <a href="#lp-main" className="lp-skip">
        Skip to content
      </a>
      <header className="lp-nav">
        <Link to="/" className="lp-wordmark" aria-label="Dreambees Nova Studio, home">
          <BrandMark />
          <span>
            Dreambees <em>Nova</em>
          </span>
        </Link>
        <nav aria-label="Page sections" className="lp-nav-links">
          <a href="#imagine">Imagine</a>
          <a href="#direct">Direct</a>
          <a href="#collect">Collect</a>
        </nav>
        <Link to="/create" className="lp-btn lp-btn-small">
          Open the studio
        </Link>
      </header>

      <main id="lp-main">
        <Hero />
        <Imagine />
        <Direct />
        <Collect />
        <Close />
      </main>

      <footer className="lp-footer">
        <div className="lp-footer-top">
          <div className="lp-footer-brand">
            <Link to="/" className="lp-wordmark" aria-label="Dreambees Nova Studio, home">
              <BrandMark />
              <span>
                Dreambees <em>Nova</em>
              </span>
            </Link>
            <p>A studio for the scenes in your head. You bring the idea; we help you see it.</p>
            <Link to="/create" className="lp-footer-cta">
              Start a scene
              <ArrowRight aria-hidden="true" />
            </Link>
          </div>

          <nav className="lp-footer-cols" aria-label="Footer">
            <div>
              <h3>Make</h3>
              <ul>
                <li>
                  <Link to="/create">New scene</Link>
                </li>
                <li>
                  <Link to="/chat">Direct a scene</Link>
                </li>
                <li>
                  <Link to="/library">Your collection</Link>
                </li>
                <li>
                  <Link to="/prompts">Your vocabulary</Link>
                </li>
                <li>
                  <Link to="/settings">Studio settings</Link>
                </li>
              </ul>
            </div>
            <div>
              <h3>Learn the craft</h3>
              <ul>
                <li>
                  <a href="#imagine">Every word is a brushstroke</a>
                </li>
                <li>
                  <a href="#direct">Directing a scene</a>
                </li>
                <li>
                  <a href="#collect">Building a body of work</a>
                </li>
              </ul>
            </div>
          </nav>
        </div>

        <div className="lp-footer-bottom">
          <p>© {new Date().getFullYear()} Dreambees. Every scene here began as a sentence.</p>
          <a href="#top" className="lp-footer-top-link">
            Back to top
            <ArrowUp aria-hidden="true" />
          </a>
        </div>

        <p className="lp-footer-giant" aria-hidden="true">
          Nova
        </p>
      </footer>
    </div>
  );
}

export default LandingPage;

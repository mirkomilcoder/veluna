"""Speech for the name listener: `gen.py part parts`."""
import glob, json, random, sys, os, warnings
warnings.filterwarnings("ignore")
import numpy as np, onnx, onnxruntime as ort
from scipy.signal import resample_poly
from piper_tts.phonemize_espeak import EspeakPhonemizer
part, parts = int(sys.argv[1]), int(sys.argv[2])
I18N = "/home/claude/veluna-repo/apps/settings/src/i18n/"
texts = {l: [x for x in json.load(open(I18N + l + ".json")).values() if isinstance(x, str) and 8 < len(x)] for l in ("uz","tr","ru","es","de","fa","ar","en")}
NAME = ["veɫʊnˈa","velunˈa","veɫunˈa","velˈuna","vɛlunˈa","vɛlˈuna","ʋeɫˈʊnæ","veɫʊnˈɑ","velunˈæ","vɛlˈuːnə","velʊnˈʌ","veɫˈunɑ","βelunˈa","vilunˈa","vælunˈa"]
HEY = ["hˈej","hˈeɪ","hˈɛj","xˈej","ˈej","hej","hˈæj"]
SALOM = ["saɫˈɔm","sælˈɑm","salˈom","ʌssaɫˈɔm","saɫɔm"]
TAIL = ["jutˈʊbni ˈɔtʃ","jutubnˈɪ ˈotʃ","telegramnˈi ˈotʃ","ˈɔtʃ","ovoznˈi pasajtˈir","soˈat netʃˈa","buɡˈun havˈo qandˈaj","musˈiqa qˈojj","kompjuternˈi ˈotʃir","ekrannˈi qulflˈa","moʃˈina jurdˈi","menɡˈa ajtib bˈer"]
HARD = ["Valentina","Medina","Malina","telegramni och","salom aziz","hey bola","hey aziz bu yoqqa kel","luna","hey luna","vel","velu","hey vel","Verona","vayrona","hey vayrona","Alyona","Yelena","salom Yelena","belgilandi","velosiped","velosipedni och","bu luna park","kelinlar","kelin keldi","hey malika","hey Madina","salom Madina","salom Malika","valyuta","valyuta kursi","volontyor","Veronika","Bruno och","yutubni och","ovozni och","musiqani och","hey Siri","hey Google","hey Alisa","Alisa","Venera","hey Venera","Vera","Lola","salom Lola","ulana","Elina","Velina","hey","salom","assalomu alaykum","olma","olmani ol","hey nima qilyapsan","Milena","Selena","salom Selena","vilka","vulqon","va luna","tuna","fortuna","laguna","hey laguna","Yevluna"]
HARD = [h for h in HARD if h not in ("Velina","Yevluna")]
SUB = {"ʋ":"v","β":"v","ɫ":"l","ɑ":"a","æ":"a","ʊ":"u","ʌ":"a","ɾ":"r","y":"i","ɔ":"o","ɛ":"e","ə":"a","ɪ":"i","ɒ":"o","ː":"","ˈ":"","ˌ":"","q":"k","χ":"h","x":"h","ʁ":"ɡ","ɡ":"g","ʃ":"s","ʒ":"z","æ":"a"}
ph = EspeakPhonemizer()
memo = {}
def say(lang, text):
    k = (lang, text)
    if k not in memo: memo[k] = " ".join("".join(s) for s in ph.phonemize(lang, text))
    return memo[k]
def fit(text, table):
    out = []
    for c in text:
        for _ in range(3):
            if c in table: out.append(c); break
            c = SUB.get(c, "")
            if not c: break
    return out
HARD += ["qalaysan","qani ketdik","kel endi","velodrom","elektron","bilan","bilanlar","ilova","ilovani och","yo'lini top","belgini yoq","kelini","beluga","veb sahifa","vebinar","telefon","telegram","yaluna","kolonna","vaksina","benzina","Galina","Karolina","Angelina","Kristina","Marina","Irina","Polina","Regina","Sabina","hey Karolina","hey Irina","salom Marina","Dilnoza","Gulnora","hey Gulnora","Lobar","Malohat","hey ukam","hey do'stim","salom ustoz","salom do'stlar","velvet","wifi ni yoq","volumni pasaytir","kulyapsan","yeyilgan","balandroq","ovozni balandlat","musiqa qo'y","Valera","hey Valera","yelkan","elon","melon","telefonni ol","lavina","vanna","voh","avval","avvaliga","hovlida","uyda","hey bolalar","bo'ladimi","oyna","oynani yop","oynani och"]
def near(rng):
    """A made-up word that is like the name and is not it."""
    name = ["v","e","l","u","n","a"]; other = {0:"mskgtnprh",1:"aou",2:"rndtmk",3:"iaeo",4:"mlrdtkgs",5:"iou"}
    where = rng.sample(range(6), rng.choice([1,1,2,2,3]))
    if not any(w in (0,2,4) for w in where): where.append(rng.choice([0,2,4]))
    for w in where: name[w] = rng.choice(other[w])
    word = "".join(name[:2]) + rng.choice(["","ˈ"]) + "".join(name[2:4]) + rng.choice(["","ˈ"]) + "".join(name[4:])
    b = rng.choice(["","",rng.choice(HEY)+" ",rng.choice(SALOM)+" "]); a = rng.choice(["","",". ",", "+rng.choice(TAIL)])
    return b + word + a
class Voice:
    def __init__(self, folder):
        path = [x for x in glob.glob(folder + "/*.onnx")][0]
        self.c = json.load(open(path + ".json")); m = onnx.load(path)
        ceil = [n.output[0] for n in m.graph.node if n.op_type == "Ceil"][0]
        m.graph.output.append(onnx.helper.make_empty_tensor_value_info(ceil))
        o = ort.SessionOptions(); o.intra_op_num_threads = 1; o.log_severity_level = 3
        self.s = ort.InferenceSession(m.SerializeToString(), o, providers=["CPUExecutionProvider"])
        self.table, self.rate, self.n = self.c["phoneme_id_map"], self.c["audio"]["sample_rate"], self.c["num_speakers"]
        self.lang = self.c["espeak"]["voice"]
        self.inputs = {i.name for i in self.s.get_inputs()}
    def speak(self, pieces, speaker, rng, slow):
        """pieces: strings; returns 16 kHz sound and where each piece ends."""
        ids, cuts = [self.table["^"][0], self.table["_"][0]], []
        for piece in pieces:
            for c in fit(piece, self.table): ids += [*self.table[c], self.table["_"][0]]
            cuts.append(len(ids))
        ids.append(self.table["$"][0])
        feed = {"input": np.array([ids], np.int64), "input_lengths": np.array([len(ids)], np.int64),
                "scales": np.array([rng.uniform(.4,.9), slow, rng.uniform(.5,1.0)], np.float32)}
        if "sid" in self.inputs: feed["sid"] = np.array([speaker], np.int64)
        sound, ceil = self.s.run(None, feed)
        sound, ceil = sound.squeeze(), np.atleast_1d(ceil.squeeze())
        at = np.concatenate([[0], np.cumsum(ceil)]) * (len(sound) / ceil.sum())
        if self.rate != 16000:
            sound = resample_poly(sound, 320, 441); at = at * 320 / 441
        peak = max(1e-3, np.abs(sound).max())
        return (sound / peak * 20000).astype(np.int16), [int(at[c]) for c in cuts]
os.makedirs("out", exist_ok=True)
folders = sorted(glob.glob("vits-piper-*"))
jobs = []
for f in folders:
    n = 1700 if "libritts" in f else 700 if "vctk" in f else 200 if "issai" in f else 150
    jobs += [(f, k, n) for k in range(1)]
for at, (folder, _, n) in enumerate(jobs):
    rng = random.Random(77000 + at * 100 + part)
    v = Voice(folder); pos, neg = [], []
    for i in range(n // parts):
        sp = rng.randrange(v.n); slow = rng.uniform(.8, 1.45) * v.c["inference"]["length_scale"]
        name = rng.choice(NAME); r = rng.random(); before = after = ""
        if r < .3: before = rng.choice(HEY) + " "
        elif r < .5: before = rng.choice(SALOM) + " "
        elif r < .6: before = rng.choice(TAIL) + rng.choice([", "," "])
        if rng.random() < .35: after = rng.choice([", "," "]) + rng.choice(TAIL)
        else: after = rng.choice([".","!","",""])
        try:
            sound, cuts = v.speak([before, name, after], sp, rng, slow)
            pos.append((sound, cuts[0] if before else 0, cuts[1]))
        except Exception as e: print(folder, e)
    for i in range(int(n * 3) // parts):
        sp = rng.randrange(v.n); slow = rng.uniform(.75, 1.3) * v.c["inference"]["length_scale"]
        r = rng.random(); l = v.lang[:2]
        if r < .45: t = near(rng)
        elif r < .7: t = say("uz", rng.choice(HARD))
        elif r < .88 or l not in texts:
            w = rng.choice(texts["uz"]).split(); a = rng.randrange(max(1, len(w) - 7)); t = say("uz", " ".join(w[a:a+8]))
        else:
            w = rng.choice(texts[l]).split(); a = rng.randrange(max(1, len(w) - 7)); t = say(v.lang, " ".join(w[a:a+8]))
        if any(x in t.replace("ˈ","").replace("ˌ","") for x in ("veɫʊnæ","veluna","ʋeɫʊnæ","vɛluːnə","veɫuna","velʊnɐ","vɪluːnə","βeluna")): continue
        try: neg.append(v.speak([t], sp, rng, slow)[0])
        except Exception as e: print(folder, e)
    name = os.path.basename(folder)[11:]
    np.savez(f"out/{name}.b{part}.npz", ps=np.concatenate([p[0] for p in pos]), pl=[len(p[0]) for p in pos], pa=[p[1] for p in pos], pe=[p[2] for p in pos],
             ns=np.concatenate(neg), nl=[len(x) for x in neg])
    print(name, len(pos), len(neg), flush=True)
print("BITDI")

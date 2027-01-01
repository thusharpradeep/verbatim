// words.dll: reads several clips at once with the same Cohere model, and gives for each of them
// exactly what CrispASR gives when it reads that clip alone.
//
// The model code is CrispASR 0.8.61, src/cohere_v2.cpp (MIT, CrispStrobe and the ggml authors). It is
// included whole and unchanged. CrispASR can already decode several pieces in one go, but only where it
// cuts a long recording itself. Here the caller gives the clips.
//
// A graphics card rounds a little differently when it works on several clips in one go. That can only
// matter where the model hesitates between two words. `near_tie` finds those clips, and they are
// decoded again one at a time, as before.
#include "cohere_v2.cpp"

#define API extern "C" __attribute__((visibility("default")))

namespace {
struct Reader {
    cohere_v2_context* c = nullptr;
    float near_tie = 0.25f;
    int alone = 0; // clips decoded one at a time because of it
};
typedef void (*Tick)(void*, int);

// `greedy_batch` without hotwords and blocks. `gap` is the smallest lead any chosen word had over the
// second best one, for each clip. `all`: the scores of every step, to measure how the rounding differs.
bool together(cohere_v2_context* c, const std::vector<const float*>& encs, const std::vector<int>& T_encs, const std::vector<int32_t>& prompt,
              std::vector<std::vector<int32_t>>& outs, std::vector<std::vector<float>>& lps, std::vector<float>& gap, std::vector<std::vector<float>>* all) {
    decode_scratch scratch_guard{c};
    const auto& hp = c->m.hp;
    const int B = (int)encs.size(), V = hp.vocab, P = (int)prompt.size();
    if (!prepare_batch(c, encs, T_encs))
        return false;
    const int limit = std::min(hp.max_length, (int)c->bt.kv_k->ne[1]) - P;
    outs.assign(B, {});
    lps.assign(B, {});
    gap.assign(B, INFINITY);
    if (all)
        all->assign(B, {});
    std::vector<int32_t> ids;
    for (int b = 0; b < B; b++)
        ids.insert(ids.end(), prompt.begin(), prompt.end());
    std::vector<float> logits;
    if (!decoder_step_batch(c, ids, P, 0, logits))
        return false;
    std::vector<char> done(B, 0);
    int n_past = P;
    for (int step = 0; step < limit; step++) {
        ids.assign(B, hp.eos);
        int live = 0;
        for (int b = 0; b < B; b++) {
            if (done[b])
                continue;
            const float* l = logits.data() + (size_t)b * V;
            const int t = (int)(std::max_element(l, l + V) - l); // the first of equals, as `pick_token`
            float second = -INFINITY;
            for (int i = 0; i < V; i++)
                if (i != t && l[i] > second)
                    second = l[i];
            gap[b] = std::min(gap[b], l[t] - second);
            if (all)
                (*all)[b].insert((*all)[b].end(), l, l + V);
            if (t == hp.eos) {
                done[b] = 1;
                continue;
            }
            outs[b].push_back(t);
            lps[b].push_back(0.0f); // the app does not use them
            ids[b] = t;
            live++;
        }
        if (live == 0 || step + 1 == limit)
            break;
        if (!decoder_step_batch(c, ids, 1, n_past, logits))
            return false;
        n_past++;
    }
    return true;
}

bool listen(Reader* r, const float* s, chunk_state& st) {
    st.mel = compute_mel(r->c->m, s + st.a, st.b - st.a, st.T);
    return st.T > 0 && run_encoder(r->c, st.mel.data(), st.T, st.enc, st.T_enc, nullptr, 0, &st.h_ctc, &st.h_wb);
}

// What `cohere_v2_transcribe_with_timestamps` does after the decoder, for one clip.
// Written as: text, 0x1e, then "start 0x1f end 0x1f word 0x1e" for each word, in 10 ms steps.
bool write(Reader* r, const float* s, chunk_state& first, const std::vector<int32_t>& prompt, const std::string& lang, std::string& out) {
    auto* c = r->c;
    const auto& hp = c->m.hp;
    std::vector<chunk_state> parts;
    auto decode_part = [&](chunk_state& st) {
        if (!listen(r, s, st) || !greedy(c, st.enc.data(), st.T_enc, prompt, 0, st.ids, &st.lp, nullptr))
            return false;
        retry_repetitive_decode(c, st.enc.data(), st.T_enc, prompt, st.ids, st.lp);
        return true;
    };
    if (!excessive_repetition(first.ids)) {
        parts.push_back(std::move(first));
    } else {
        const bool recovered = retry_repetitive_decode(c, first.enc.data(), first.T_enc, prompt, first.ids, first.lp);
        if (recovered || !decode_in_parts(s, first.a, first.b, hp.sample_rate, hp.hop, decode_part, parts)) {
            parts.clear();
            parts.push_back(std::move(first));
        }
    }
    std::vector<std::string> texts;
    std::string joined, words;
    double offset_s = 0.0;
    for (auto& st : parts) {
        const std::string t = detok(c->m, st.ids);
        if (!t.empty()) {
            texts.push_back(t);
            joined += t;
            std::vector<word_time> cw;
            std::string err;
            if (align_words(c, t, lang, st.mel.data(), st.T, st.h_ctc, st.h_wb, st.T_enc, true, cw, err))
                for (auto& w : cw) {
                    const float a = (float)(std::round((offset_s + w.t0) * 100.0) / 100.0), b = (float)(std::round((offset_s + w.t1) * 100.0) / 100.0);
                    words += std::to_string(std::lround(a * 100.0f)) + '\x1f' + std::to_string(std::lround(b * 100.0f)) + '\x1f' + w.word + '\x1e';
                }
        }
        offset_s += st.T * (double)hp.hop / hp.sample_rate;
    }
    const std::string sep = no_space_language(lang, joined) ? "" : " ";
    for (size_t i = 0; i < texts.size(); i++)
        out += (i ? sep : "") + texts[i];
    out += '\x1e' + words;
    return true;
}
} // namespace

API void* words_open(const char* model, int threads, int gpu) {
    auto p = cohere_v2_context_default_params();
    p.n_threads = threads;
    p.verbosity = 0;
    p.use_gpu = gpu != 0;
    p.word_timestamps = true;
    auto* c = cohere_v2_init_from_file(model, p);
    if (!c)
        return nullptr;
    auto* r = new Reader;
    r->c = c;
    return r;
}
API void words_close(void* h) {
    if (auto* r = (Reader*)h) {
        cohere_v2_free(r->c);
        delete r;
    }
}
API void words_near_tie(void* h, float v) { ((Reader*)h)->near_tie = v; }
API int words_alone(void* h) { return ((Reader*)h)->alone; }
API void words_free(char* p) { free(p); }

// One text for all clips, with 0x1d after each. Null when something fails; then nothing may be used.
API char* words_read(void* h, const float* const* clips, const int* len, int n, const char* language, Tick tick, void* ud) {
    auto* r = (Reader*)h;
    auto* c = r->c;
    const std::string lang = language && *language ? language : "auto";
    std::vector<int32_t> prompt;
    if (!build_prompt(c->m, language, nullptr, prompt))
        return nullptr;
    std::vector<chunk_state> cs(n);
    for (int i = 0; i < n; i++) {
        cs[i].b = len[i];
        if (len[i] > c->m.hp.max_clip_s * c->m.hp.sample_rate || !listen(r, clips[i], cs[i]))
            return nullptr;
        if (tick)
            tick(ud, i + 1);
    }
    std::vector<float> gap(n, 0.0f);
    if (n > 1) {
        std::vector<const float*> encs;
        std::vector<int> tes;
        for (auto& st : cs) {
            encs.push_back(st.enc.data());
            tes.push_back(st.T_enc);
        }
        std::vector<std::vector<int32_t>> outs;
        std::vector<std::vector<float>> lps;
        if (!together(c, encs, tes, prompt, outs, lps, gap, nullptr))
            return nullptr;
        for (int i = 0; i < n; i++) {
            cs[i].ids = std::move(outs[i]);
            cs[i].lp = std::move(lps[i]);
        }
    }
    std::string out;
    for (int i = 0; i < n; i++) {
        if (n == 1 || !(gap[i] > r->near_tie)) {
            cs[i].ids.clear();
            cs[i].lp.clear();
            if (!greedy(c, cs[i].enc.data(), cs[i].T_enc, prompt, 0, cs[i].ids, &cs[i].lp, nullptr))
                return nullptr;
            r->alone += n > 1;
        }
        if (!write(r, clips[i], cs[i], prompt, lang, out))
            return nullptr;
        out += '\x1d';
    }
    return strdup(out.c_str());
}

// How far the two ways differ in the lead of the best word over the second best, at most, over these
// clips, as long as both choose the same words. Only a lead smaller than this can turn into another
// word. Negative when something fails.
API float words_rounding(void* h, const float* const* clips, const int* len, int n, const char* language) {
    auto* r = (Reader*)h;
    auto* c = r->c;
    std::vector<int32_t> prompt;
    if (n < 2 || !build_prompt(c->m, language, nullptr, prompt))
        return -1;
    std::vector<chunk_state> cs(n);
    std::vector<const float*> encs;
    std::vector<int> tes;
    for (int i = 0; i < n; i++) {
        cs[i].b = len[i];
        if (!listen(r, clips[i], cs[i]))
            return -1;
        encs.push_back(cs[i].enc.data());
        tes.push_back(cs[i].T_enc);
    }
    std::vector<std::vector<int32_t>> outs;
    std::vector<std::vector<float>> lps, all;
    std::vector<float> gap;
    if (!together(c, encs, tes, prompt, outs, lps, gap, &all))
        return -1;
    const size_t V = c->m.hp.vocab;
    float most = 0;
    for (int i = 0; i < n; i++) {
        std::vector<int32_t> ids;
        std::vector<float> one;
        if (!greedy(c, encs[i], tes[i], prompt, 0, ids, nullptr, &one))
            return -1;
        auto lead = [&](const float* l) {
            const size_t t = std::max_element(l, l + V) - l;
            float second = -INFINITY;
            for (size_t k = 0; k < V; k++)
                if (k != t)
                    second = std::max(second, l[k]);
            return l[t] - second;
        };
        for (size_t k = 0; (k + 1) * V <= std::min(one.size(), all[i].size()); k++) {
            // after a different word the two can no longer be compared
            if (k > 0 && (k > ids.size() || k > outs[i].size() || ids[k - 1] != outs[i][k - 1]))
                break;
            const float* a = one.data() + k * V;
            const float* b = all[i].data() + k * V;
            const bool same = std::max_element(a, a + V) - a == std::max_element(b, b + V) - b;
            most = std::max(most, std::fabs(lead(a) - (same ? lead(b) : -lead(b))));
        }
        if (getenv("WORDS_SHOW"))
            fprintf(stderr, "clip %d: %zu words pieces, same %d, smallest lead %.3f, largest difference so far %.5f\n", i, ids.size(), ids == outs[i], gap[i], most);
    }
    return most;
}

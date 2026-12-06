"""An exact observed prefix for one bounded fictional Pulse support window."""
from receipt_traces import COPD_WINDOW_ARMS, copd_window
from study_inputs import copd_window_request, require


def prepare_extension(old_request, extended_request):
    """Admit only appended observations, not a changed model or actions."""
    old_event,on,off,old_grid=copd_window_request(old_request)
    event,new_on,new_off,grid=copd_window_request(extended_request)
    require(extended_request.startswith(old_request) and (event,new_on,new_off)==(old_event,on,off)
            and len(grid)>len(old_grid) and grid[:len(old_grid)]==old_grid,
            "a support-window extension may only append observations after the original frontier")
    return old_grid,grid


def validated_trace(raw, request, grid):
    require(isinstance(raw,bytes) and 0<len(raw)<=16384 and raw.isascii() and raw.endswith(b"\n"),
            "invalid bounded support-window trajectory")
    rows=raw[:-1].split(b"\n")
    copd_window(rows,request)
    width=1+len(grid)
    return rows[:2],[rows[2+i*width:2+(i+1)*width] for i in range(len(COPD_WINDOW_ARMS))]


def compare_observed_prefix(old_request, old_result, extended_request, extended_result):
    """Compare every encoded observation including clocks and mode labels."""
    short,long=prepare_extension(old_request,extended_request)
    before,old=validated_trace(old_result,old_request,short)
    after,new=validated_trace(extended_result,extended_request,long)
    require(before==after,"support-window identity, units or declared scope changed")
    for mode,a,b in zip(COPD_WINDOW_ARMS,old,new,strict=True):
        require(a[0]==b[0],"support-window arm witness changed")
        for t,prior,recomputed in zip(short,a[1:],b[1:1+len(short)],strict=True):
            require(prior==recomputed,f"support-window prefix changed in {mode.decode('ascii')} at {t} ms")
    arms=len(COPD_WINDOW_ARMS)
    return {"frontier_ms":short[-1],"extended_frontier_ms":long[-1],"matched_arms":arms,
            "matched_rows":arms*len(short),"matched_signal_values":6*arms*len(short),
            "matched_mode_labels":arms*len(short),"appended_rows":arms*(len(long)-len(short))}


def compare_pinned_receipts(prior_raw, prior_pin, later_raw, later_pin, decode_receipt):
    """Compare two independently pinned receipts without invoking either solver."""
    from study_inputs import SHA_RE, digest

    require(all(isinstance(pin,str) and SHA_RE.fullmatch(pin) and digest(raw)==pin
                for raw,pin in ((prior_raw,prior_pin),(later_raw,later_pin))),
            "support-window receipt does not match the operator-supplied digest")
    prior,first_request,first_trace=decode_receipt(prior_raw)
    later,later_request,later_trace=decode_receipt(later_raw)
    require(prior["identity"]==later["identity"],"different native execution identity")
    fields=compare_observed_prefix(first_request,first_trace,later_request,later_trace)
    return {"schema":"simumonde-p01-support-window-prefix-v1","scope":"fictional-training-only",
            "prior_receipt_sha256":prior_pin,"extended_receipt_sha256":later_pin,
            **fields,"solver_executed":False,"native_state_restored":False,
            "authenticity_established":False,"clinical_validation":False}

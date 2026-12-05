"""Numerically solve the fixed anonymous reference using a non-OSP solver."""
import math

from independent_transport_model import OBSERVER_IDS, STATE_IDS
from private_osp_runtime import require

METHODS = ("Radau","LSODA")
RTOL = 3e-11
ATOL = 2e-12
MAX_EVALS = 120000


def simulate(model, solver, method):
    """Split at the exact source event so both solvers see the same pre-boundary sample."""
    require(method in METHODS,"unrecognized independent solver method")
    event=model.event_time()
    grid=model.grid
    require(grid[0]==0. and event in grid[1:-1] and grid[-1]==1440.,"unsupported independent time frontier")
    index=grid.index(event)
    evaluations=0

    def derivative(t,values):
        nonlocal evaluations
        evaluations+=1
        require(evaluations<=MAX_EVALS and math.isfinite(t) and len(values)==len(STATE_IDS)
                and all(math.isfinite(x) for x in values),"independent solver exceeded numeric bounds")
        return model.derivatives(float(t),values)

    def segment(start,end,state,times):
        result=solver(derivative,(start,end),state,t_eval=times,method=method,
                      rtol=RTOL,atol=ATOL,max_step=3.0)
        require(bool(result.success) and tuple(result.t)==times
                and len(result.y)==len(STATE_IDS) and all(len(column)==len(times) for column in result.y),
                "independent solver did not provide the exact requested grid")
        matrix=list(zip(*result.y,strict=True))
        require(all(math.isfinite(x) and -1e-8<=x<=1440. for row in matrix for x in row),
                "independent solver state exceeds numeric bounds")
        return matrix

    prefix=segment(grid[0],event,model.initial_state(),grid[:index+1])
    continued=model.after_event(event,prefix[-1])
    require(math.isclose(math.fsum(continued)-math.fsum(prefix[-1]),10.,
                         rel_tol=0.,abs_tol=1e-10),"unexpected abstract event update")
    suffix=segment(event,grid[-1],continued,grid[index+1:])
    combined=prefix+suffix
    observed=[model.observe(t,state) for t,state in zip(grid,combined,strict=True)]
    require(all(math.isfinite(x) and -1e-8<=x<=1440. for row in observed for x in row),
            "independent observer exceeds numeric bounds")
    states={str(i):[float(row[n]) for row in combined] for n,i in enumerate(STATE_IDS)}
    observers={str(i):[float(row[n]) for row in observed] for n,i in enumerate(OBSERVER_IDS)}
    return {"dates":list(grid),"states":states,"observers":observers,"evaluations":evaluations}

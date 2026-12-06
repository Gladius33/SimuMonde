"""Verify two different cell-free convergence axes against their appropriate references."""
from decimal import Decimal, localcontext
import math
from scalar_diffusion_verify import INTENT, NUMBER, PI, decimal_cos, require

SCHEMA=b"simumonde-biofvm-scalar-refinement-v1"
HEADER=b"simumonde-biofvm-scalar-refinement-native-v1\t1.14.2\t"+INTENT
COMPLETE=b"complete\t6\t104\tno-biological-model"
GRID=(("joint",8,64),("joint",16,256),("joint",32,1024),
      ("time-only",16,16),("time-only",16,32),("time-only",16,64))
MAX_WIRE=4096
BOUND=5e-11


def parse(raw):
    require(type(raw) is bytes and 0<len(raw)<=100 and raw.isascii() and raw.endswith(b"\n"),
            "invalid closed refinement input")
    fields=raw[:-1].split(b"\n")
    require(len(fields)==2 and fields[0]==SCHEMA
            and fields[1] in (b"coefficient-milli\t125",b"coefficient-milli\t250",b"coefficient-milli\t500"),
            "unsupported refinement coefficient")
    return int(fields[1].split(b"\t")[1])


def exact(cells, steps, milli):
    with localcontext() as ctx:
        ctx.prec=70
        D=Decimal(milli)/1000
        modes=[decimal_cos(PI*(Decimal(i)+Decimal("0.5"))/cells) for i in range(cells)]
        eigenvalue=2*cells*cells*(1-decimal_cos(PI/cells))
        backward_euler=(1+D*eigenvalue/steps)**(-steps)
        continuous=(-D*PI*PI).exp()
        semidiscrete=(-D*eigenvalue).exp()
        expected=[float(1+Decimal("0.25")*value*backward_euler) for value in modes]
        return expected,[float(value) for value in modes],float(continuous),float(semidiscrete)


def verify(request,native):
    milli=parse(request)
    require(type(native) is bytes and 0<len(native)<=MAX_WIRE and native.isascii() and native.endswith(b"\n"),
            "invalid native refinement output")
    rows=native[:-1].split(b"\n")
    require(len(rows)==9 and rows[:2]==[HEADER,f"coefficient-milli\t{milli}".encode("ascii")]
            and rows[-1]==COMPLETE,"unexpected coefficient, grid count or native scope")
    reported={"joint":[],"time-only":[]}
    max_point=max_inventory=0.
    for raw,(family,cells,steps) in zip(rows[2:-1],GRID,strict=True):
        fields=raw.split(b"\t")
        head=f"row\t{family}\t{cells}\t{steps}".encode("ascii").split(b"\t")
        require(len(fields)==4+cells and fields[:4]==head and all(NUMBER.fullmatch(t) for t in fields[4:]),
                "missing or unordered refinement cells")
        values=list(map(float,fields[4:]))
        require(all(0.75-BOUND<=x<=1.25+BOUND for x in values),"scalar is outside prescribed range")
        expected,basis,continuous,semidiscrete=exact(cells,steps,milli)
        max_point=max(max_point,max(abs(a-b) for a,b in zip(values,expected,strict=True)))
        max_inventory=max(max_inventory,abs(math.fsum(values)/cells-1))
        amplitude=8.*math.fsum((value-1)*weight for value,weight in zip(values,basis,strict=True))/cells
        target=continuous if family=="joint" else semidiscrete
        error=abs(amplitude-target)
        require(0<error<0.1,"unresolved or unexpectedly large amplitude error")
        reported[family].append({"cells":cells,"steps":steps,"amplitude":amplitude,"reference":target,
                                 "absolute_amplitude_error":error})
    require(max(max_point,max_inventory)<=BOUND,"native values do not match discrete reflection or inventory")
    for family,lo,hi in (("joint",3.7,4.4),("time-only",1.85,2.25)):
        stages=reported[family]
        ratios=[stages[i]["absolute_amplitude_error"]/stages[i+1]["absolute_amplitude_error"] for i in range(2)]
        require(all(lo<=ratio<=hi for ratio in ratios),"refinement did not reduce errors at expected rates")
        reported[family]={"stages":stages,"observed_error_ratios":ratios}
    return {"scope":INTENT.decode("ascii"),"coefficient_milli":milli,"compared_values":104,
            "maximum_oracle_error":max_point,"maximum_mean_inventory_error":max_inventory,
            "pointwise_absolute_bound":BOUND,"clinical_validation":False,"contains_cells":False,
            "joint_is_not_a_pure_spatial_order_claim":True,"references":reported}

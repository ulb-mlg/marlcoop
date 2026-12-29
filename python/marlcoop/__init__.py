"""Cooperation profiles, symbolic modelling and bounded certification."""

from .generation import Admits, PoolExhausted, Predicate, Requires, Solvable, canonical, generate
from .graph import Help, TemporalCooperationGraph
from .model import Assignment, Model
from .profiles import Asymmetric, Convergent, Cooperative, Divergent, FullyCoupled, Interdependent, Profile, Sequential
from .solver import BoundedEncoding, Certificate, Encoding, Solver, certify

TCG = TemporalCooperationGraph
coop = Cooperative
asym = Asymmetric
seq = Sequential
inter = Interdependent
div = Divergent
conv = Convergent
fully = FullyCoupled

__all__ = [
    "TCG",
    "Admits",
    "Assignment",
    "Asymmetric",
    "BoundedEncoding",
    "Certificate",
    "Convergent",
    "Cooperative",
    "Divergent",
    "Encoding",
    "FullyCoupled",
    "Help",
    "Interdependent",
    "Model",
    "PoolExhausted",
    "Predicate",
    "Profile",
    "Requires",
    "Sequential",
    "Solvable",
    "Solver",
    "TemporalCooperationGraph",
    "asym",
    "canonical",
    "certify",
    "conv",
    "coop",
    "div",
    "fully",
    "generate",
    "inter",
    "seq",
]

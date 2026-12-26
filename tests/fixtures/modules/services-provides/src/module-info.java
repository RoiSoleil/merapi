module m {
    provides p.H with p.H;
    provides p.S with p.H, p.E, p.I, p.N.A, p.N.B, p.N.C, p.N.D, p.N.F, p.N.G;
    provides p.S with p.I;
    provides Runnable with p.I;
}

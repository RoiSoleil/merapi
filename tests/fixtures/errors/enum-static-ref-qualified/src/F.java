class F {
    int a = this.b + 1;
    int b = this.a;
    static int s = F.t;
    static int t = 2;
    int c = this.c;
    F self = this;
    int d = self.e;
    int e;
}
enum G {
    X { int k = X.n + G.X.n + this.n; void m() { int q = X.n; } }, Y;
    static int n;
    static final int K = 1;
    G() { X.n = 3; int z = X.K; Runnable r = () -> System.out.println(Y.n); }
    void p() { int w = X.n; }
    int f = X.n;
    static int g = X.n;
}

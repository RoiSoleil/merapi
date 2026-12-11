class T {
    void m() {
        pc.G.cleanUnusedStr("x");
        pc.G.cleanChainUnused("x");
        pc.G.cleanChain2Unused("x");
        pc.G.cleanUnusedRet();
        pc.GB raw = new pc.GB();
        raw.u("x");
        raw.cu("x");
    }
}

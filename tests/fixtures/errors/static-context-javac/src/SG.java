class SG<T> {
    class In { static int K = 1; static void sm() {} }
    static void s() { Object c = In.class; int k = In.K; In.sm(); Object o = (In) null; boolean b = c instanceof In; In[] arr = new In[0]; }
}

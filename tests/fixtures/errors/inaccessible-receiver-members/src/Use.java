public class Use extends p.Api {
    void run() {
        String a = p.Api.make().prot();
        String b = p.Api.make().name;
        String c = p.Api.many()[0].hi();
        int d = p.Api.many().length;
        Object e = p.Api.many().clone();
        String f = p.Api.many()[0].name;
    }
}

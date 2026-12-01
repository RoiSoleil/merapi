import java.util.List;

public class A {
    static class Run<J> {
        class Artifact { }
        List<Artifact> getArtifacts() { return null; }
    }
    static class Build extends Run<String> { }
    static class Other extends Run<Integer> { }

    void m(Build b, Other o) {
        List<Build.Artifact> fine = b.getArtifacts();
        List<Run.Artifact> raw = b.getArtifacts();
        List<Build.Artifact> mismatch = o.getArtifacts();
        Run<String>.Artifact one = fine.get(0);
        Other.Artifact two = one;
    }
}

import java.util.ArrayList;
import java.util.List;

public class Main {
    static abstract class Job<J extends Job<J, R>, R extends Run<J, R>> { }
    static abstract class Run<J extends Job<J, R>, R extends Run<J, R>> {
        class Artifact {
            final String relativePath;
            Artifact(String p) { relativePath = p; }
        }
        List<Artifact> getArtifacts() {
            List<Artifact> r = new ArrayList<>();
            r.add(new Artifact("dir/lodge"));
            return r;
        }
    }
    static abstract class Build<P extends Project<P, B>, B extends Build<P, B>> extends Run<P, B> { }
    static abstract class Project<P extends Project<P, B>, B extends Build<P, B>> extends Job<P, B> { }
    static final class FreeStyleProject extends Project<FreeStyleProject, FreeStyleBuild> { }
    static final class FreeStyleBuild extends Build<FreeStyleProject, FreeStyleBuild> { }

    static List<FreeStyleBuild.Artifact> kept;

    public static void main(String[] args) {
        FreeStyleBuild b = new FreeStyleBuild();
        List<FreeStyleBuild.Artifact> artifacts = b.getArtifacts();
        FreeStyleBuild.Artifact artifact = artifacts.getFirst();
        kept = artifacts;
        System.out.println(artifact.relativePath + " " + kept.size());
    }
}

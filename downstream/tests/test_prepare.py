import os, pathlib, shutil, subprocess, tempfile, unittest

SCRIPT=pathlib.Path(__file__).resolve().parents[1]/'prepare.sh'

def git(repo,*args):
    return subprocess.check_output(['git','-C',str(repo),*args],stderr=subprocess.STDOUT,text=True).strip()

class SyncTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root=pathlib.Path(self.tmp.name)
        self.up=self.root/'up'
        self.up.mkdir()
        git(self.up,'init','-b','main')
        self.identity(self.up)
        self.write(self.up,'app.txt','original\n')
        self.write(self.up,'unrelated.txt','old\n')
        git(self.up,'add','.')
        git(self.up,'commit','-m','upstream')
        self.fork=self.root/'fork'
        subprocess.run(['git','clone',str(self.up),str(self.fork)],check=True,capture_output=True)
        self.identity(self.fork)
        (self.fork/'downstream').mkdir()
        self.write(self.fork,'downstream/watch-paths.txt','# empty\n')
        self.write(self.fork,'app.txt','custom\n')
        git(self.fork,'add','.')
        git(self.fork,'commit','-m','downstream customization')
        self.original=git(self.fork,'rev-parse','HEAD')

    def identity(self,repo):
        git(repo,'config','user.name','Test')
        git(repo,'config','user.email','test@example.invalid')

    def write(self,repo,name,text):
        (repo/name).write_text(text)

    def upstream_change(self,path):
        self.write(self.up,path,'new upstream\n')
        git(self.up,'add','.')
        git(self.up,'commit','-m','upstream edit')

    def run_prepare(self,force=False):
        env=dict(os.environ,UPSTREAM_URL=str(self.up),FORCE_BUILD=str(force).lower())
        return subprocess.run(['bash',str(SCRIPT),str(self.root/'artifact')],env=env,cwd=self.fork,text=True,capture_output=True)

    def test_clean_merge_keeps_customization(self):
        self.upstream_change('unrelated.txt')
        result=self.run_prepare()
        self.assertEqual(result.returncode,0,result.stderr)
        self.assertEqual((self.fork/'app.txt').read_text(),'custom\n')
        self.assertEqual((self.fork/'unrelated.txt').read_text(),'new upstream\n')
        self.assertTrue((self.root/'artifact/candidate.bundle').is_file())

    def test_overlap_stops(self):
        self.upstream_change('app.txt')
        result=self.run_prepare()
        self.assertNotEqual(result.returncode,0)
        self.assertIn('app.txt',result.stderr)
        self.assertEqual(git(self.fork,'rev-parse','HEAD'),self.original)
        self.assertFalse((self.root/'artifact/candidate.bundle').exists())

    def test_watched_path_stops(self):
        self.write(self.fork,'downstream/watch-paths.txt','unrelated.txt\n')
        git(self.fork,'add','.')
        git(self.fork,'commit','-m','watch')
        self.upstream_change('unrelated.txt')
        result=self.run_prepare()
        self.assertNotEqual(result.returncode,0)
        self.assertIn('unrelated.txt',result.stderr)

    def test_already_published_skips(self):
        git(self.fork,'update-ref','refs/remotes/origin/published',self.original)
        result=self.run_prepare()
        self.assertEqual(result.returncode,0,result.stderr)
        self.assertIn('needed=false',result.stdout)
        self.assertFalse((self.root/'artifact/candidate.bundle').exists())

    def test_force_rebuild(self):
        git(self.fork,'update-ref','refs/remotes/origin/published',self.original)
        result=self.run_prepare(force=True)
        self.assertEqual(result.returncode,0,result.stderr)
        self.assertIn('needed=true',result.stdout)

    def test_upstream_rewrite_stops(self):
        self.upstream_change('unrelated.txt')
        git(self.fork,'fetch',str(self.up),'main')
        git(self.fork,'update-ref','refs/remotes/origin/upstream',git(self.fork,'rev-parse','FETCH_HEAD'))
        git(self.up,'reset','--hard','HEAD~1')
        result=self.run_prepare()
        self.assertNotEqual(result.returncode,0)
        self.assertIn('history changed',result.stderr)

if __name__=='__main__': unittest.main()
